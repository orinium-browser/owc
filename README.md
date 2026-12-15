# OWC — Orinium Web Compatibility

OWC is a Web compatibility reference for the Orinium browser.
This repository holds the CSS dataset, the Rust tooling that validates and
generates it, and the Rust static site generator that publishes it.

The current scope is **CSS properties, value types and CSS functions**.
Descriptors, at-rules, selectors and keywords are not part of the dataset.

Records are grouped by namespace. CSS lives in `data/css/` and is published
under `/css/`. Other namespaces, for example JavaScript, can be added as
`data/js/` and `/js/` later without changing the CSS paths.

## Pipeline

1. Records are hand-written as TOML: properties in `data/css/properties/`,
   value types in `data/css/types/` and functions in `data/css/functions/`.
2. Tombi lints each file against the matching JSON Schema while you edit.
3. `owc validate` loads every file, checks it against the JSON Schema and
   applies dataset rules in Rust, including type references.
4. `owc build` writes `dist/<namespace>/properties.json`,
   `dist/<namespace>/types.json`, `dist/<namespace>/functions.json` and
   `dist/manifest.json` for every namespace it finds in `data/`.
5. `owc-site` reads those JSON files and writes the static website to
   `site/dist`.
6. A push to `main` publishes `site/dist` to the `gh-pages` branch.

Every step is Rust. There is no database, no backend server and no JavaScript
build step.

## Repository structure

```text
owc/
├── .github/workflows/     ci.yml (pull requests), deploy.yml (main)
├── data/
│   ├── metadata/          dataset.toml (name, version, schema version)
│   └── css/               the CSS namespace
│       ├── properties/    one TOML file per CSS property
│       ├── types/         one TOML file per CSS value type
│       └── functions/     one TOML file per CSS function
├── schema/
│   └── css/
│       ├── property.schema.json
│       ├── type.schema.json
│       └── function.schema.json
├── crates/
│   ├── owc-core/          shared domain types (Serde)
│   ├── owc-dataset/       loader, validator, JSON generator
│   ├── owc-cli/           `owc validate` and `owc build`
│   └── owc-site/          static website generator (`owc-site`)
├── site/
│   ├── public/            styles.css, site.js and app.js
│   ├── templates/         base.html, the shared page frame
│   └── dist/              generated website (not committed)
├── .tombi.toml            maps the schemas to the data directories
└── Cargo.toml             Cargo workspace
```

The dataset has no code, the Rust crates do not know about the site layout, and
the site generator does not hardcode any property.

## Prerequisites

- Rust 1.85 or newer (edition 2024).
- Optional: [Tombi](https://tombi-toml.github.io/tombi/) for schema validation
  and formatting in your editor.

## Validate the dataset

```bash
cargo run -p owc-cli -- validate
```

The command prints a summary and exits with status 1 when a file is invalid.
Errors name the file, the field and the problem, for example:

```text
error: data/css/properties/display.toml: 1 problem(s) found
  - types[0]: unknown type "nope" (no file in data/css/types/)
```

You can point the tool at other directories:

```bash
cargo run -p owc-cli -- validate --data data --schema schema/css/property.schema.json
```

## Build the generated JSON

```bash
cargo run -p owc-cli -- build
```

This validates first and then writes one pair of files per namespace:

- `dist/<namespace>/properties.json` — property records, sorted by name. Each
  record keeps its type references and its Orinium support status.
- `dist/<namespace>/types.json` — value type records, sorted by name.
- `dist/<namespace>/functions.json` — function records, sorted by name.
- `dist/manifest.json` — dataset name, dataset version, schema version, format
  version and the record counts of each namespace.

The output paths come from the namespace name. Neither the generator nor the
CLI has a list of namespaces.

The output is deterministic: the same input always produces the same bytes. Do
not commit `dist/`.

## Build the website

```bash
cargo run -p owc-site
```

The generator reads `manifest.json`, loads every namespace that it lists,
copies `site/public/` (CSS and JavaScript) and writes the complete static site
into `site/dist`. The JSON under `data/` is copied per namespace, so a new
namespace needs no change in `owc-site`. The shared page frame comes from
`site/templates/base.html`; edit that file to change the header, footer or
meta tags. Its placeholders are `{{title}}`, `{{description}}`,
`{{stylesheet}}`, `{{site_script}}`, `{{home}}`, `{{nav}}`, `{{sidebar}}`,
`{{related}}` and `{{body}}`.

```text
site/dist/
├── index.html                      namespace list
├── app.js                          search script
├── styles.css
├── data/
│   ├── manifest.json               the generated JSON, for download
│   └── css/
│       ├── properties.json
│       ├── types.json
│       └── functions.json
└── css/
    ├── index.html                  property list with search
    ├── functions/index.html        function list with search
    ├── functions/<name>/index.html
    ├── properties/<name>/index.html
    ├── types/index.html
    └── types/<name>/index.html
```

It clears `site/dist` before it writes, so no page from an earlier build stays
behind.

Options:

```bash
cargo run -p owc-site -- --help
```

- `--data DIR` — directory with the generated JSON (default `dist`).
- `--public DIR` — static assets (default `site/public`).
- `--out DIR` — output directory (default `site/dist`).
- `--base PATH` — path prefix for links (default `/`). The environment
  variable `OWC_BASE` sets the same value. Use `/owc` when the site is served
  from `https://<owner>.github.io/owc/`.

## Run the website locally

Build the data and the site, then serve the output with any static file server:

```bash
cargo run -p owc-cli -- build
cargo run -p owc-site
cd site/dist
python3 -m http.server 8000
```

Open <http://localhost:8000/> for the namespace list and
<http://localhost:8000/css/> for the property list. The default base path is
`/`, so the links match
a server that serves `site/dist` at the root. The site uses only static files,
so the server does not run any code.

For a local test of a project site at `/owc/`, build with `--base /owc`, put
the files under a directory named `owc`, and serve the parent directory:

```bash
cargo run -p owc-site -- --base /owc
mkdir -p /tmp/owc-preview/owc && cp -r site/dist/. /tmp/owc-preview/owc/
cd /tmp/owc-preview && python3 -m http.server 8001
```

The base path must match the URL path. If it does not, the browser asks for a
CSS file that does not exist and the page shows no styles.

`owc-site` clears `site/dist` before it writes. Restart the static server after
a rebuild if your server holds the old directory open.

## Branches

- `main` — all source files: Rust code, TOML dataset, JSON Schema, site assets
  and workflows. Generated output is never committed here.
- `gh-pages` — only the built static site. The deployment workflow writes it;
  do not edit it by hand.

## Deployment

`.github/workflows/deploy.yml` runs on every push to `main`:

1. Install the Rust toolchain.
2. Run the Rust tests and `owc validate`. A failure stops the job here.
3. Run `owc build` to generate the JSON.
4. Run `owc-site` with `OWC_BASE=/<repository>` to build the static site.
5. Publish `site/dist` to `gh-pages` with `peaceiris/actions-gh-pages`
   (`force_orphan: true`), so no obsolete file from an earlier deployment
   survives.

The workflow has `contents: write` and a `concurrency` group that keeps
deployments in order. A failed validation or build never reaches the publish
step, so a broken dataset never changes the published site.

`.github/workflows/ci.yml` runs the same tests, validation, JSON generation and
site build for every pull request to `main`. It never deploys.

## GitHub Pages setup

The workflows cannot enable Pages for you. Do this once in the repository:

1. Open **Settings → Pages**.
2. Set **Source** to **Deploy from a branch**.
3. Set **Branch** to `gh-pages` and the folder to **/ (root)**.
4. Save. The first deployment creates the branch.

Do not select the "GitHub Actions" source: this project publishes to the
`gh-pages` branch instead of using the Pages artifact flow.

If the repository is not named `owc`, the deployed path changes with the
repository name; the workflow passes `OWC_BASE=/<repository>` for you.

## Data format

Each file in `data/css/properties/` defines exactly one CSS property. The file
name must match the `name` field.

```toml
name = "display"
description = "Specifies the display behavior of an element."

categories = ["layout"]

[[values]]
syntax = "block"
support = "supported"
type = "display-outside"

[[values]]
syntax = "block flow"
support = "supported"
type = "display-inside"

[[specifications]]
name = "CSS Display Module Level 3"
url = "https://www.w3.org/TR/css-display-3/"
```

`values` is required and lists the values that the property accepts, in the form
written after the property name. Each value has its own `support` status. When
the status is `partial`, the value can also have a `reason`:

```toml
[[values]]
syntax = "grid"
support = "partial"
reason = "Grid layout is not implemented yet."

type = "display-legacy"
```

`reason` is optional. The tool reports an error when a value uses `reason` with
any status other than `partial`, when a value repeats, or when a value is empty.

Every value must name the value type it belongs to with `type`. The name must
match a file in `data/css/types/`. The site groups those values under a row for
the type, so the table shows which values belong together.

`support` is optional and defaults to `unknown`, so a value with no status is
listed as unknown until someone checks it. `type` is always required.

`display` uses these types: `<display-outside>`, `<display-inside>`,
`<display-box>`, `<display-listitem>`, `<display-legacy>` and
`<css-wide-keyword>`. A value with two keywords (for example `block flow`) is
grouped under the type of its last keyword.

Every property also has one value with `type = "property-itself"`. Its `syntax`
must match the property name, and its `support` is the status of the property:

```toml
[[values]]
syntax = "display"
support = "supported"
type = "property-itself"
```

The site does not show this value as a row. The status of the other values does
not change the property status, so one partial value keeps the property
supported when this value says supported.

The site shows the reason next to the badge in the support table.

`types` is an optional list of type names; each name must match a file in
`data/css/types/`. The tool reports an unknown or repeated name with the file
and the field.

A property value that an associated type (`types` or `inline_types`) defines
but the property does not list in `values` is added from the type. The added
value has that associated type as its `type`. Explicit property values take
precedence over inferred values, and a value that more than one associated
type defines is added only once. Type marker values (`type-itself`) are not
inferred.

A property file has no `[orinium]` table. The loader rejects the table, also
when no schema is configured. The loader copies the `support` of the
`property-itself` value into the property status. When that value has no
`support`, the property status is `unknown`.

A type file also uses `[[values]]`. One value has `type = "type-itself"`. The
loader reads the support of that value and writes it into the type status. A
`[orinium]` table is not allowed.

A type record in `data/css/types/color.toml`:

```toml
name = "color"
kind = "type"
description = "A color value, such as `red` or `#ff0066`."
syntax = "<color>"

[[specifications]]
name = "CSS Color Module Level 4"
url = "https://www.w3.org/TR/css-color-4/"

[[values]]
syntax = "color"
support = "supported"
type = "type-itself"
```

A type record can also link one of its values to a function. For example, the
`color` type lists `rgb()` as a supported value, and that value links to the
`rgb` function page:

```toml
[[values]]
syntax = "rgb()"
support = "supported"
type = "color"
```

A property can also define a value type inline in its `inline_types` array.
Use this for a type that has no dedicated file in `data/css/types/`. Inline
types are merged into the namespace type list and can be referenced by `types`
and by value `type` fields. They do not get a type page and are not listed on
the type list page. A dedicated type file takes precedence over an inline type
with the same name.

A function file in `data/css/functions/` defines exactly one CSS function. The
file name must match the `name` field:

```toml
name = "rgb"
kind = "function"
description = "Defines a color in the sRGB color space."
syntax = "rgb()"

[[specifications]]
name = "CSS Color Module Level 4"
url = "https://www.w3.org/TR/css-color-4/"

[[values]]
syntax = "rgb"
support = "supported"
type = "function-itself"

[[values]]
syntax = "<number>"
support = "supported"
type = "number"
```

`values` lists the argument values of the function. One value must have
`type = "function-itself"` with `syntax` equal to the function name (without
parentheses); its `support` becomes the status of the function. Other values name
the type of each argument with `type`. The loader checks that every non-`function-itself`
`type` matches a file in `data/css/types/`.

A function record also accepts `rev`, `specifications` and the same value fields
(`syntax`, `support`, optional `reason`) as properties and types.

The site renders a function page with the same layout as a type page: breadcrumb,
support badge, rev line, description, values table with per-value badges,
specifications and "Used by". When a type lists a function value such as
`rgb()`, that value links to the function page from the type page.

The site shows both directions of each link: a property lists its types, and a
type page lists the properties that use it. Each property page also has an
"Orinium support" table: one row for the property, then its values grouped under
their value types, each with its own badge. A property with no values and no
types shows one row.

`data/metadata/dataset.toml` holds the dataset name, the dataset version, the
schema version and a description. The schema version is independent from the
dataset version.

## Schema evolution

- Prefer backward-compatible changes.
- New fields are optional or have defaults.
- Do not change the meaning or type of an existing field.
- For a breaking change, migrate the whole dataset and update `schema_version`.

Property files carry no schema version of their own. The current schema version
is the `schema_version` field in `data/metadata/dataset.toml`. Removing the
`keywords` field was a breaking change, so a change like that needs a new schema
version.

## Namespaces

`data/<namespace>/` holds the records, and the site serves them under
`/<namespace>/`. The only namespace today is `css`:

- `data/css/properties/*.toml` → `/css/properties/<name>/`
- `data/css/types/*.toml` → `/css/types/<name>/`
- `data/css/functions/*.toml` → `/css/functions/<name>/`
- `dist/css/*.json` → `/data/css/*.json`

The manifest lists every namespace with its record counts, for example
`"namespaces": { "css": { "property_count": 4, "type_count": 10,
"function_count": 1 } }`. Schemas
follow the same layout: `schema/css/property.schema.json`,
`schema/css/type.schema.json` and `schema/css/function.schema.json`.

`owc validate` and `owc build` find the namespaces from the directories in
`data/`. A directory with a `properties/` directory is a namespace, and
`metadata/` is skipped. The `types/` directory is optional. Adding `data/<name>/properties/*.toml` and
`data/<name>/types/*.toml` is enough for the loader, the JSON output and the
site to pick it up. The navigation on every page has one link per namespace,
so it follows the same list. Only the record schemas are still `css`-only. The Rust tooling currently
reads only `css`; the paths leave room for `js` later without moving CSS URLs.

## Tests

```bash
cargo test --workspace
```

The tests cover TOML parsing, schema and rule validation, duplicate detection,
type reference checks, deterministic JSON generation, HTML escaping, base path
links, support badges and page output.
