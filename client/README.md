# AURA — Client

Angular frontend for AURA, a personal net worth tracker. It talks to the Rust/Axum backend in
`../server` over a REST API. See `../CLAUDE.md` for the full API reference and data conventions.

## Pages

- **Overview** (`/overview`) — net worth, why it changed, cash and investments, passive income.
- **Month close** (`/close`) — paycheck, cards, investments, banks, then review and update.
- **Spending** (`/spending`) — by type and category, trips and projects, one-offs.
- **Investments** (`/investments`) — holdings and gains, one section per currency.
- **History** (`/history`) — every saved month and what happened in it, and search across all items.

The server calculates every figure, and the pages only display them:

- `services/finance.service.ts`: every call to the API, and the data it sends and receives
- `services/pages.ts`: what the server sends for each page
- `services/store.ts`: what the tabs share, such as the loading status and how money is shown
- `services/forms.ts`: the forms, shown in the dialog in `components/form-dialog`
- `services/model.ts`: shared names, dates and lists

## Development server

```bash
npm install   # the first time
npm start     # = ng serve, http://localhost:4200
```

The backend (`cd ../server && cargo run`) must be running too: every page gets its data from it.
`npm start` passes calls to `/api` on to `http://127.0.0.1:3000`.

## Building

```bash
npm run build
```

Compiles the project into `dist/`. The backend serves that build on `http://localhost:3000`, so
the development server isn't needed to use the app.

## Running unit tests

Uses the [Vitest](https://vitest.dev/) test runner:

```bash
npx ng test --watch=false
```

## Formatting

```bash
npx prettier --write <file>
```

## Additional Resources

This project was scaffolded with [Angular CLI](https://github.com/angular/angular-cli).
For CLI command references, see the
[Angular CLI Overview and Command Reference](https://angular.dev/tools/cli).
