use super::overview::Range;
use super::*;
use crate::db::{Database, send_items, test_pool};
use sqlx::SqlitePool;
use std::sync::Arc;

/// November is closed, with NT$1,000 in the only bank.
async fn new_db() -> Db {
    let pool = test_pool().await;
    let db = Arc::new(Database {
        pool,
        live: Default::default(),
    });
    run(
        &db.pool,
        "INSERT INTO bank_accounts VALUES ('a', 'Bank', 'TWD', 1000, NULL);
         INSERT INTO cards VALUES ('Visa'), ('Master');
         INSERT INTO historical_assets (month, bank_usd, bank_twd, market_value_usd,
            market_value_twd, cost_basis_usd, cost_basis_twd, usd_twd_rate)
         VALUES ('2026-11', 0, 1000, 0, 0, 0, 0, 30);",
    )
    .await;
    db
}

fn json(page: impl serde::Serialize) -> serde_json::Value {
    serde_json::to_value(page).unwrap()
}

async fn run(pool: &SqlitePool, sql: &str) {
    sqlx::raw_sql(sql).execute(pool).await.unwrap();
}

async fn add(db: &Db, id: &str, date: &str, amount: f64, more: &str) {
    run(
        &db.pool,
        &format!(
            "INSERT INTO cash_flow (id, date, description, category, amount, currency, type, step)
             VALUES ('{id}', '{date}', 'Lunch', 'Food & Dining', {amount}, 'TWD', 'outflow', 'banks');
             UPDATE cash_flow SET {more} WHERE id = '{id}'"
        ),
    )
    .await;
}

async fn on(db: &Db, today: &str) -> Book {
    Book::load_on(db, today.to_string()).await.unwrap()
}

#[tokio::test]
async fn a_month_stays_until_it_is_closed() {
    let db = new_db().await;
    let now = async |today: &str| on(&db, today).await.page(()).now;
    let first = now("2026-12-25").await;
    assert_eq!(
        (first.closing.as_str(), first.closing_over),
        ("2026-12", false)
    );
    assert_eq!(first.closing_day, "2026-12-25");
    let late = now("2027-03-20").await;
    assert_eq!(
        (late.closing.as_str(), late.closing_over),
        ("2026-12", true)
    );
    assert_eq!(late.closing_day, "2026-12-31");
}

#[tokio::test]
async fn the_first_month_can_be_closed_late() {
    let db = new_db().await;
    run(&db.pool, "DELETE FROM historical_assets").await;
    let closing = async |today: &str| on(&db, today).await.closing();
    // Nothing entered yet: the current month, whichever it is.
    assert_eq!(closing("2026-12-25").await, "2026-12");
    assert_eq!(closing("2027-01-02").await, "2027-01");
    // An item is enough for its month to stay, but not one of a later month.
    add(&db, "1", "2027-02-01", 1.0, "tag = NULL").await;
    assert_eq!(closing("2026-12-25").await, "2026-12");
    add(&db, "2", "2026-12-05", 1.0, "tag = NULL").await;
    let now = on(&db, "2027-01-02").await.page(()).now;
    assert_eq!((now.closing.as_str(), now.closing_over), ("2026-12", true));
    // Once a month is updated, an older item doesn't move it back.
    run(
        &db.pool,
        "INSERT INTO historical_assets (month, bank_usd, bank_twd, market_value_usd,
            market_value_twd, cost_basis_usd, cost_basis_twd, usd_twd_rate, updated_at)
         VALUES ('2026-12', 0, 1000, 0, 0, 0, 0, 30, '2026-12-28T10:00:00')",
    )
    .await;
    add(&db, "3", "2026-11-05", 1.0, "tag = NULL").await;
    assert_eq!(closing("2027-01-02").await, "2026-12");
    run(
        &db.pool,
        "UPDATE historical_assets SET closed_at = '2027-01-02T10:00:00'",
    )
    .await;
    assert_eq!(closing("2027-01-02").await, "2027-01");
}

#[tokio::test]
async fn the_other_tabs_wait_for_an_update() {
    let db = new_db().await;
    add(&db, "1", "2026-12-05", 100.0, "tag = NULL").await;
    add(&db, "2", "2026-12-05", 7.0, "tag = NULL").await;
    let mut conn = db.pool.acquire().await.unwrap();
    send_items(&mut conn, "2026-12").await.unwrap();
    drop(conn);
    assert!(on(&db, "2026-12-25").await.waiting().is_empty());
    run(
        &db.pool,
        "UPDATE cash_flow SET amount = 90 WHERE id = '1'; DELETE FROM cash_flow WHERE id = '2'",
    )
    .await;
    add(&db, "3", "2026-12-06", 8.0, "tag = NULL").await;
    let book = on(&db, "2026-12-25").await;
    let ids: Vec<&str> = book.waiting().iter().map(|x| x.row.id.as_str()).collect();
    assert_eq!(ids, ["3", "1", "2"]);
    let shown: Vec<f64> = book.flows().iter().map(|f| f.amount).collect();
    assert_eq!(shown, [100.0, 7.0]);
    assert_eq!(json(book.spending(""))["months"][0]["spent"], 107.0);
}

#[tokio::test]
async fn the_review_compares_the_month_as_it_stands() {
    let db = new_db().await;
    let review = async |today: &str| json(on(&db, today).await.close())["review"].clone();
    // The balance isn't from this month yet.
    assert!(review("2026-12-31").await["balances_on"].is_null());
    run(
        &db.pool,
        "UPDATE bank_accounts SET balance = 9000, updated_date = '2026-12-20'",
    )
    .await;
    add(&db, "1", "2026-12-28", 100.0, "tag = NULL").await;
    let r = review("2026-12-31").await;
    assert_eq!(r["balances_on"], "2026-12-20");
    assert_eq!(r["moved_since"], 1);
    assert_eq!((&r["cash"], &r["net"]), (&json(9000.0), &json(9000.0)));
    let summary = &r["summary"];
    assert_eq!(summary["unexplained"], 8100.0);
    assert_eq!(summary["matters"], true);
    assert_eq!(summary["apart"][0]["amount"], 8100.0);
    // November has no balance per account, so the change is per currency.
    let details = summary["lines"][1]["details"].as_array().unwrap();
    assert_eq!(details.len(), 1);
    assert_eq!(details[0]["label"], "Taiwan dollar accounts");
    assert_eq!(details[0]["value"]["amount"], 8000.0);
}

#[tokio::test]
async fn reminds_of_what_came_in_each_of_the_last_three_months() {
    let db = new_db().await;
    for (i, date) in ["2026-09-11", "2026-10-11", "2026-11-11"]
        .iter()
        .enumerate()
    {
        let card = "step = 'cards', payment_source = 'Visa'";
        add(&db, &format!("v{i}"), date, 1.0, card).await;
        let pay = "step = 'paycheck', category = 'Salary', type = 'inflow'";
        add(&db, &format!("s{i}"), date, 2.0, pay).await;
    }
    let card = "step = 'cards', payment_source = 'Master'";
    add(&db, "m", "2026-11-11", 3.0, card).await;
    let steps = async || {
        let page = json(on(&db, "2026-12-25").await.close());
        page["review"]["forgotten"].clone()
    };
    let found = steps().await;
    assert_eq!(
        (&found[0]["step"], &found[1]["step"]),
        (&1.into(), &2.into())
    );
    assert!(
        found[1]["text"]
            .as_str()
            .unwrap()
            .starts_with("No purchases for Visa in December.")
    );
    let card = "step = 'cards', payment_source = 'Visa'";
    add(&db, "n", "2026-12-11", 1.0, card).await;
    assert_eq!(steps().await.as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn a_removed_card_stays_while_this_month_has_its_items() {
    let db = new_db().await;
    let card = "step = 'cards', payment_source = 'Visa'";
    add(&db, "old", "2026-11-11", 1.0, card).await;
    add(&db, "new", "2026-12-11", 2.0, card).await;
    run(&db.pool, "DELETE FROM cards WHERE name = 'Visa'").await;
    let shown = async || {
        let page = json(on(&db, "2026-12-25").await.close());
        let cards = page["cards"].as_array().unwrap().iter();
        let cards = cards.map(|c| (c["name"].clone(), c["total"].clone()));
        assert_eq!(page["forms"]["cards"], serde_json::json!(["Master"]));
        cards.collect::<Vec<_>>()
    };
    let master = ("Master".into(), 0.0.into());
    assert_eq!(shown().await, [master.clone(), ("Visa".into(), 2.0.into())]);
    run(&db.pool, "DELETE FROM cash_flow WHERE id = 'new'").await;
    assert_eq!(shown().await, [master]);
}

#[tokio::test]
async fn a_correction_shows_on_overview() {
    let db = new_db().await;
    run(
        &db.pool,
        "INSERT INTO securities (ticker, currency, name, type) VALUES ('A', 'TWD', 'A', 'stock');
         INSERT INTO investments (id, ticker, currency, shares, cost_basis) VALUES ('i', 'A', 'TWD', 10, 400);
         INSERT INTO historical_assets (month, bank_usd, bank_twd, market_value_usd, market_value_twd,
            cost_basis_usd, cost_basis_twd, usd_twd_rate, updated_at)
         VALUES ('2026-12', 0, 1000, 0, 500, 0, 400, 30, '2026-12-20T10:00:00');
         INSERT INTO holding_snapshots (month, ticker, name, currency, shares, price, cost_basis)
         VALUES ('2026-12', 'A', 'A', 'TWD', 10, 50, 400);",
    )
    .await;
    let mut conn = db.pool.acquire().await.unwrap();
    holdings::correct(&mut conn, "i", 10.0, 300.0)
        .await
        .unwrap();
    drop(conn);
    let book = on(&db, "2026-12-25").await;
    let overview = json(book.overview(Range::Ytd));
    assert_eq!(overview["months"][1]["gain"], 200.0);
    let investments = json(book.investments());
    assert_eq!(investments["sections"][0]["cost"], 300.0);

    // A live price shows on both tabs, and December closed keeps its own.
    db.live.write().await.prices.insert("A".into(), 60.0);
    let shown = async || {
        let book = on(&db, "2026-12-25").await;
        let (overview, investments) = (json(book.overview(Range::Ytd)), json(book.investments()));
        let gain = |v: &serde_json::Value| v.as_f64().unwrap();
        (
            gain(&overview["months"][1]["gain"]),
            gain(&investments["sections"][0]["gain"]),
        )
    };
    assert_eq!(shown().await, (300.0, 300.0));
    // A split doesn't change the value: 20 units, at half the price.
    let mut conn = db.pool.acquire().await.unwrap();
    holdings::correct(&mut conn, "i", 20.0, 300.0)
        .await
        .unwrap();
    drop(conn);
    db.live.write().await.prices.clear();
    assert_eq!(shown().await, (200.0, 200.0));
    db.live.write().await.prices.insert("A".into(), 30.0);
    assert_eq!(shown().await, (300.0, 300.0));
    run(
        &db.pool,
        "UPDATE historical_assets SET closed_at = '2026-12-31T10:00:00' WHERE month = '2026-12'",
    )
    .await;
    assert_eq!(shown_overview(&db).await, 200.0);
}

async fn shown_overview(db: &Db) -> f64 {
    let overview = json(on(db, "2026-12-25").await.overview(Range::Ytd));
    overview["months"][1]["gain"].as_f64().unwrap()
}

/// December updated, with 100 units of A that were imported for NT$5,000, at 80.
async fn with_an_import() -> Db {
    let db = new_db().await;
    run(
        &db.pool,
        "INSERT INTO securities (ticker, currency, name, type) VALUES ('A', 'TWD', 'A', 'stock');",
    )
    .await;
    update(&db).await;
    let mut conn = db.pool.acquire().await.unwrap();
    holdings::import(&mut conn, ("A", "TWD"), 100.0, 5000.0, Some(80.0))
        .await
        .unwrap();
    drop(conn);
    db
}

async fn update(db: &Db) {
    let request = serde_json::json!({"month": "2026-12"});
    let prices = HashMap::from([("A".to_string(), 80.0)]);
    let request = serde_json::from_value(request).unwrap();
    crate::handlers::save_snapshot(&db.pool, &request, Some(30.0), &prices)
        .await
        .unwrap();
}

/// A label's value in the summary, in Overview's bridge, or in what was earned.
fn value(list: &serde_json::Value, label: &str, key: &str) -> f64 {
    let row = list
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["label"] == label);
    row.map_or(0.0, |x| x[key].as_f64().unwrap())
}

#[tokio::test]
async fn an_import_shows_at_once() {
    let db = with_an_import().await;
    let id = {
        let book = on(&db, "2026-12-25").await;
        let overview = json(book.overview(Range::Ytd));
        let month = &overview["months"][1];
        assert_eq!(month["net"], 9000.0);
        // Their cost is no change: only the gain they bring is.
        assert_eq!(value(&month["bridge"], "Shares imported", "value"), 0.0);
        assert_eq!(value(&month["bridge"], "Total change", "value"), 3000.0);
        assert_eq!(
            (&month["change"], &month["change_since_first"]),
            (&json(3000.0), &json(3000.0))
        );
        assert_eq!(value(&month["bridge"], "Unrealized gains", "value"), 3000.0);
        assert_eq!(value(&month["bridge"], "Unexplained", "value"), 0.0);
        for live in [true, false] {
            let summary = json(book.summary("2026-12", live));
            assert_eq!(summary["unexplained"], 0.0);
            assert_eq!(summary["apart"][0]["amount"], 0.0);
            let line = |label| value(&summary["lines"], label, "value");
            assert_eq!(line("Shares imported"), 0.0); // it moved no money
            assert_eq!(line("Money put into investments"), 0.0);
        }
        let investments = json(book.investments());
        let item = &investments["sections"][0]["holdings"][0]["items"][0];
        assert_eq!(item["imported"], true);
        item["id"].as_str().unwrap().to_string()
    };
    let mut conn = db.pool.acquire().await.unwrap();
    holdings::remove_import(&mut conn, &id).await.unwrap();
    drop(conn);
    let overview = json(on(&db, "2026-12-25").await.overview(Range::Ytd));
    assert_eq!(overview["months"][1]["net"], 1000.0);
}

#[tokio::test]
async fn a_corrected_cost_moves_to_the_sale_on_every_tab() {
    let db = with_an_import().await;
    let correct = async |cost: f64| {
        let mut conn = db.pool.acquire().await.unwrap();
        let id: String = sqlx::query_scalar("SELECT id FROM investments")
            .fetch_one(&mut *conn)
            .await
            .unwrap();
        holdings::correct(&mut conn, &id, 60.0, cost).await.unwrap();
    };
    run(
        &db.pool,
        "INSERT INTO trades (id, date, kind, ticker, shares, amount, cost_basis, currency)
         VALUES ('s', '2026-12-20', 'sell', 'A', 40, 3000, 0, 'TWD');
         UPDATE bank_accounts SET balance = 4000",
    )
    .await;
    update(&db).await;
    let shown = async || {
        let book = on(&db, "2026-12-25").await;
        assert!(book.waiting().is_empty());
        let (overview, investments) = (json(book.overview(Range::Ytd)), json(book.investments()));
        let month = &overview["months"][1];
        let summary = json(book.summary("2026-12", true));
        assert_eq!(value(&month["bridge"], "Unexplained", "value"), 0.0);
        assert_eq!(summary["unexplained"], 0.0);
        [
            month["net"].as_f64().unwrap(),
            value(&month["bridge"], "Sales and premiums", "value"),
            value(&summary["lines"], "Sales and premiums", "value"),
            value(&investments["earned"], "Gains from sales", "twd"),
            investments["sections"][0]["gain"].as_f64().unwrap(),
        ]
    };
    assert_eq!(shown().await, [8800.0, 1000.0, 1000.0, 1000.0, 1800.0]);
    correct(3800.0).await;
    assert_eq!(shown().await, [8800.0, 1800.0, 1800.0, 1800.0, 1000.0]);
    // Only what moved this month is listed: here, what the sold units had cost.
    for live in [true, false] {
        let summary = json(on(&db, "2026-12-25").await.summary("2026-12", live));
        let line = summary["lines"].as_array().unwrap().last().unwrap();
        assert_eq!(line["value"], -1200.0);
        assert_eq!(line["details"].as_array().unwrap().len(), 1);
        assert_eq!(line["details"][0]["value"]["amount"], -1200.0);
    }
    update(&db).await;
    assert_eq!(shown().await, [8800.0, 1800.0, 1800.0, 1800.0, 1000.0]);

    // In January there is no sale to correct. Nothing is unexplained then, and
    // December stays as it was.
    let close = serde_json::json!({"month": "2026-12", "close": true});
    let january = serde_json::json!({"month": "2027-01"});
    let prices = HashMap::from([("A".to_string(), 80.0)]);
    for request in [close, january] {
        let request = serde_json::from_value(request).unwrap();
        crate::handlers::save_snapshot(&db.pool, &request, Some(30.0), &prices)
            .await
            .unwrap();
    }
    correct(3000.0).await;
    let book = on(&db, "2027-01-05").await;
    let overview = json(book.overview(Range::Year));
    let month = |at: usize| overview["months"][at]["bridge"].clone();
    assert_eq!(value(&month(1), "Sales and premiums", "value"), 1800.0);
    for label in ["Unexplained", "Unrealized gains"] {
        assert_eq!(value(&month(2), label, "value"), 0.0);
    }
    for live in [true, false] {
        let summary = json(book.summary("2027-01", live));
        assert_eq!(summary["unexplained"], 0.0);
        assert_eq!(
            value(&summary["lines"], "Money put into investments", "value"),
            0.0
        );
        // The balance is the same as in December.
        assert!(
            summary["lines"][1]["details"]
                .as_array()
                .unwrap()
                .is_empty()
        );
    }
}

#[tokio::test]
async fn an_update_is_needed_after_any_change() {
    let db = new_db().await;
    let up_to_date = async || on(&db, "2026-12-31").await.page(()).now.up_to_date;
    assert!(!up_to_date().await);
    update(&db).await;
    assert!(up_to_date().await);
    for sql in [
        "UPDATE bank_accounts SET balance = 1200",
        "INSERT INTO cash_flow (id, date, description, category, amount, currency, type, step)
         VALUES ('x', '2026-12-05', 'Lunch', 'Food & Dining', 5, 'TWD', 'outflow', 'banks')",
        "INSERT INTO loans VALUES ('l', 'Loan', 'TWD', 900, NULL)",
    ] {
        run(&db.pool, sql).await;
        assert!(!up_to_date().await);
        update(&db).await;
        assert!(up_to_date().await);
    }
}

/// Saved months one after the other, with 100 more in the bank each time.
async fn save_months(db: &Db, first: &str, count: u32) {
    let mut month = first.to_string();
    for i in 1..=count {
        let bank = 100 * i;
        run(
            &db.pool,
            &format!(
                "INSERT OR REPLACE INTO historical_assets (month, bank_twd, usd_twd_rate)
                 VALUES ('{month}', {bank}, 30)"
            ),
        )
        .await;
        month = next_month(&month);
    }
}

#[tokio::test]
async fn growth_starts_from_the_month_before_its_range() {
    let db = new_db().await;
    let shown = async |range: Range| {
        let page = json(on(&db, "2027-12-25").await.overview(range));
        let months = page["months"].as_array().unwrap();
        let (first, last) = (&months[0], months.last().unwrap());
        assert!(first["change_since_first"].is_null());
        let grown = last["change_since_first"].as_f64().unwrap_or(0.0);
        (first["month"].as_str().unwrap().to_string(), grown)
    };
    let longer = async || {
        let page = json(on(&db, "2027-12-25").await.overview(Range::Ytd));
        (page["has_1y"] == true, page["has_3y"] == true)
    };
    let from = |month: &str, grown: f64| (month.to_string(), grown);

    // The first year: every range shows the same.
    save_months(&db, "2026-01", 12).await;
    for range in [Range::Ytd, Range::Year, Range::ThreeYears] {
        assert_eq!(shown(range).await, from("2026-01", 1100.0));
    }
    assert_eq!(longer().await, (false, false));

    save_months(&db, "2026-01", 13).await;
    assert_eq!(shown(Range::Ytd).await, from("2026-12", 100.0));
    assert_eq!(shown(Range::Year).await, from("2026-01", 1200.0));
    assert_eq!(longer().await, (true, false));

    save_months(&db, "2026-01", 14).await;
    assert_eq!(shown(Range::Year).await, from("2026-02", 1200.0));
    assert_eq!(shown(Range::ThreeYears).await, from("2026-01", 1300.0));
    assert_eq!(longer().await, (true, true));

    // In December a year back is also the year so far.
    save_months(&db, "2023-01", 48).await;
    run(
        &db.pool,
        "DELETE FROM historical_assets WHERE month > '2026-12'",
    )
    .await;
    assert_eq!(shown(Range::Ytd).await, from("2025-12", 1200.0));
    assert_eq!(shown(Range::Year).await, from("2025-12", 1200.0));
    assert_eq!(shown(Range::ThreeYears).await, from("2023-12", 3600.0));
    assert_eq!(longer().await, (true, true));
}

#[tokio::test]
async fn each_year_has_its_own_changes_and_passive_income() {
    let db = new_db().await;
    save_months(&db, "2026-11", 4).await;
    let interest = "type = 'inflow', category = 'Interest Income'";
    add(&db, "1", "2026-12-05", 7.0, interest).await;
    add(&db, "2", "2027-01-05", 5.0, interest).await;
    let page = json(on(&db, "2027-02-25").await.overview(Range::Ytd));
    let years = page["years"].as_array().unwrap();
    assert_eq!(years.len(), 2);
    let (old, new) = (&years[0], &years[1]);
    assert_eq!((&old["year"], &new["year"]), (&json("2026"), &json("2027")));
    let total = |year: &serde_json::Value| value(&year["bridge"], "Total change", "value");
    assert_eq!((total(old), total(new)), (100.0, 200.0));
    assert_eq!(old["passive"]["total"], 7.0);
    assert_eq!(new["passive"]["total"], 5.0);
    assert_eq!(new["passive"]["year_before"], 7.0);
}

#[tokio::test]
async fn spending_is_about_one_year() {
    let db = new_db().await;
    save_months(&db, "2026-11", 3).await;
    let trip = "tag = 'Osaka 2027-01'";
    add(&db, "1", "2026-12-05", 100.0, trip).await;
    add(&db, "2", "2027-01-05", 30.0, trip).await;
    add(&db, "3", "2027-01-06", 4.0, "spending_type = 'one_off'").await;
    let book = on(&db, "2027-01-25").await;
    let new = json(book.spending(""));
    assert_eq!(new["year"], "2027");
    assert_eq!(new["years"], serde_json::json!(["2026", "2027"]));
    assert_eq!(new["months"].as_array().unwrap().len(), 1);
    assert_eq!(new["totals"]["left"], -34.0);
    assert_eq!(new["flexible"]["total"], 30.0);
    assert_eq!(new["one_offs"]["total"], 4.0);
    assert_eq!(new["tags"][0]["total"], 30.0);
    assert_eq!(new["tags"][0]["all_years"], 130.0);
    let old = json(book.spending("2026"));
    assert_eq!(old["totals"]["flexible"], 100.0);
    assert_eq!(old["tags"][0]["total"], 100.0);
    assert_eq!(old["one_offs"]["total"], 0.0);
    // A year without anything shows the newest.
    assert_eq!(json(book.spending("2020"))["year"], "2027");
}

#[tokio::test]
async fn cash_comes_from_the_bank_of_last_time() {
    let db = new_db().await;
    let bank = async || json(on(&db, "2026-12-25").await.close())["cash_bank"].clone();
    assert!(bank().await.is_null());
    run(
        &db.pool,
        "INSERT INTO bank_accounts VALUES ('b', 'Other', 'TWD', 0, NULL)",
    )
    .await;
    let from = |id: &str| format!("account_id = '{id}', cash_withdrawn = 1");
    add(&db, "1", "2026-11-30", 5.0, &from("b")).await;
    add(&db, "2", "2026-10-31", 5.0, &from("a")).await;
    add(&db, "3", "2026-12-05", 5.0, "account_id = 'a'").await;
    assert_eq!(bank().await, "b");
}
