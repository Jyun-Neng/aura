# User guide

AURA works in months. During the month, everything is entered in **Month close**. An **Update**
sends it to the other tabs, and a **Close** locks the month and moves on to the next one.

To try this without your own data, start AURA without a `config.yaml`: it opens with sample data.

## Set up your own data

Start with an empty database, as described in the [README](../README.md#use-your-own-database), then:

1. **Investments > Import shares**: each stock, ETF or fund you already own, with its units and
   total cost. Use the plain ticker for Taiwan, such as `0050`, and pick TWD.
2. **Month close > Cards > Add a card**: each credit card.
3. **Month close > Banks > Add a bank**: each account, with its currency and balance.
4. **Month close > Review and update > Add a loan**: a personal loan, in TWD. Leave out a mortgage.
   AURA counts neither the home nor its mortgage.

AURA starts with the current month, and past months can't be added. From the second month on, it
can also explain what changed.

> **Close your first month on its last day.** If the next month begins first, Month close moves on
> without it. See [Troubleshooting](#troubleshooting) if that happened. Later months can be closed
> late.

## Enter a month

The steps can be done in any order, and on several days.

| Step | What to enter |
|---|---|
| 1. Paycheck | Pay and deductions, as on the payslip. **Copy last month's paycheck** to start from it |
| 2. Cards | Every purchase on each bill, and cashback on the bill. Add a foreign fee to its purchase |
| 3. Investments | Purchases, sales, vested stock, option premiums, dividends and fund payouts |
| 4. Banks | Other money in and out, such as rent, a loan payment, interest and cash withdrawn |
| 5. Review and update | The balance of every account and loan, then Update |

- **Card purchases count in the month the bill is paid**, not the month of the purchase.
- **Dividends** are entered as received, after tax and fees.
- **Transfers between your own accounts** aren't entered.
- **Cash** counts as spending when it is withdrawn, so don't enter what it was spent on.

### Spending types

Each expense has a category, which says what was bought, and a type, which says how much choice
there was:

- **Fixed**: comes regularly and is hard to change soon, such as insurance or a subscription.
- **Flexible**: changes with your choices, such as food.
- **One-off**: large or irregular, such as furniture. Spending lists these separately.

### Trips and projects

Give expenses the same tag to see what they cost together, such as `Osaka 2027-04` or `Kitchen`. A
tag is either a trip or a project. Flexible spending on a trip counts as Travel on the Spending
tab, whatever its category.

A tag has to be set before the month closes.

## Update and close

**Update** saves the balances, prices and exchange rate of that moment, and sends the items to the
other tabs. Do it as often as you like. Until the next one, new entries show only in Month close.

From the last day of the month, the button changes to **Close** once nothing has changed since the
last update. **A closed month can't be changed or reopened**, so check the summary first.

A month closed late uses the balances and prices of the day it is closed, not of its last day.

### Not explained

The summary compares what you recorded with how your balances changed:

> cash change + money put into investments − (income − spending) − gains from sales and premiums

What is left is **Not explained**. It is usually a missing or doubled entry, or an old balance. AURA
treats less than NT$1,000 as rounding. It is only a hint: the month can still be closed.

## How the figures are calculated

Totals are in Taiwan dollars. Each month uses its own exchange rate.

| Figure | Meaning |
|---|---|
| Net worth | Cash + investments at market value − loans |
| Without investment gains | The same, with investments at cost |
| Unrealized gains | How much the gain on what you hold changed |
| Stock vested | Value of vested stock on the day it vested. It is pay, not a gain |
| US dollar | The effect of a new exchange rate on what you had in US dollars |
| Loan repaid | How much the loan went down. The whole payment is also in your spending |
| Passive income | Dividends, fund payouts and bank interest |

A sale takes the oldest units first (FIFO), and its gain is what you received minus what those units
had cost.

Imported shares raise net worth, but don't count as growth.

## Splits and corrections

- **Split, stock dividend or wrong cost**: in Investments, open the holding and edit the units or
  total cost of the purchase. This shows on every tab at once.
- **Wrong entry in the open month**: click it in Month close to change or delete it, then update.
- **Wrong entry in a closed month**: can't be corrected.

## Troubleshooting

**A price or the exchange rate is missing.** Choose **Try again** in Review and update, or type it
in. AURA won't save a month with a guess in it.

**The first month wasn't closed in time.** Before you update the new month, close the old one with
this command, with the month filled in. It uses today's prices and the balances AURA has now, and
can't be undone.

```bash
curl -X POST http://localhost:3000/api/snapshots \
  -H 'Content-Type: application/json' \
  -d '{"month": "2026-12", "close": true}'
```

**"Can't listen on 127.0.0.1:3000".** AURA is already running, or another program uses the port. To
use another one, start it with `AURA_PORT=3001 cargo run`.

**"Database not found".** Check the path in `server/config.yaml`. AURA never creates your database
by itself, so that a missing folder doesn't look like an empty one.

**"Restart Aura to finish the update".** The pages are newer than the running server. Stop it with
Ctrl+C and start it again.
