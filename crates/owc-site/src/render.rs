//! Builds the HTML pages from the generated JSON.

use std::fs;
use std::path::{Path, PathBuf};

use owc_core::{
    CssType, Function, MANIFEST_FILE_NAME, Manifest, Namespace, OriniumSupport, Property,
    PropertyValue, Specification, SupportStatus,
};
use serde::de::DeserializeOwned;

use crate::html::{BASE_TEMPLATE, escape, link, render};
use crate::{Error, Result};

/// Records loaded from the generated JSON.
#[derive(Debug, Clone)]
pub struct SiteData {
    /// Dataset metadata.
    pub manifest: Manifest,
    /// Namespaces, in manifest key order.
    pub namespaces: Vec<Namespace>,
}

impl SiteData {
    /// Read `manifest.json` and one pair of record files for each namespace.
    pub fn load(dir: &Path) -> Result<Self> {
        let manifest: Manifest = read_json(&dir.join(MANIFEST_FILE_NAME))?;

        let mut namespaces = Vec::with_capacity(manifest.namespaces.len());
        for name in manifest.namespaces.keys() {
            let namespace_dir = dir.join(name);
            let mut properties: Vec<Property> = read_json(&namespace_dir.join("properties.json"))?;
            let mut types: Vec<CssType> = read_json(&namespace_dir.join("types.json"))?;
            let mut functions: Vec<Function> = read_json(&namespace_dir.join("functions.json"))?;

            properties.sort_by(|left, right| left.name.cmp(&right.name));
            types.sort_by(|left, right| left.name.cmp(&right.name));
            functions.sort_by(|left, right| left.name.cmp(&right.name));

            namespaces.push(Namespace::new(name.clone(), properties, types, functions));
        }

        Ok(Self {
            manifest,
            namespaces,
        })
    }
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let source = fs::read_to_string(path).map_err(|source| Error::Io {
        path: path.to_path_buf(),
        action: "read file",
        source,
    })?;

    serde_json::from_str(&source).map_err(|error| Error::Json {
        path: path.to_path_buf(),
        message: error.to_string(),
    })
}

/// Write every page into `out`. Static assets and JSON are copied separately.
pub fn write_pages(data: &SiteData, base: &str, out: &Path) -> Result<()> {
    let names: Vec<String> = data
        .namespaces
        .iter()
        .map(|namespace| namespace.name.clone())
        .collect();
    let mut pages = vec![
        (PathBuf::from("index.html"), home_page(data, &names, base)),
        (
            PathBuf::from("search/index.html"),
            search_page(&names, base),
        ),
        (
            PathBuf::from("search-index.json"),
            search_index(data, base)?,
        ),
    ];

    for namespace in &data.namespaces {
        let root = PathBuf::from(&namespace.name);
        pages.push((
            root.join("index.html"),
            namespace_page(namespace, &names, base),
        ));
        pages.push((
            root.join("properties/index.html"),
            index_page(namespace, &data.manifest, &names, base),
        ));
        pages.push((
            root.join("types/index.html"),
            type_index_page(namespace, &names, base),
        ));
        pages.push((
            root.join("functions/index.html"),
            function_index_page(namespace, &names, base),
        ));

        for property in &namespace.properties {
            pages.push((
                root.join("properties")
                    .join(&property.name)
                    .join("index.html"),
                property_page(property, namespace, &names, base),
            ));
        }
        for css_type in &namespace.types {
            if !has_type_page(namespace, &css_type.name) {
                continue;
            }
            pages.push((
                root.join("types").join(&css_type.name).join("index.html"),
                type_page(css_type, namespace, &names, base),
            ));
        }
        for function in &namespace.functions {
            pages.push((
                root.join("functions")
                    .join(&function.name)
                    .join("index.html"),
                function_page(function, namespace, &names, base),
            ));
        }
    }

    for (relative, html) in pages {
        let path = out.join(&relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|source| Error::Io {
                path: parent.to_path_buf(),
                action: "create page directory",
                source,
            })?;
        }
        fs::write(&path, html).map_err(|source| Error::Io {
            path,
            action: "write page",
            source,
        })?;
    }

    Ok(())
}

/// The current page, used to mark the active sidebar link.
enum CurrentPage<'a> {
    Home,
    Search,
    NamespaceOverview,
    PropertiesIndex,
    Property(&'a str),
    TypesIndex,
    Type(&'a str),
    FunctionsIndex,
    Function(&'a str),
}

fn sidebar(
    namespace: Option<&Namespace>,
    names: &[String],
    current: &CurrentPage,
    base: &str,
) -> String {
    let mut html = String::new();

    let Some(namespace) = namespace else {
        html.push_str("        <p class=\"sidebar-title\">OWC</p>\n");
        let overview = [
            sidebar_item(
                &link(base, ""),
                "Home",
                matches!(current, CurrentPage::Home),
            ),
            sidebar_item(
                &link(base, "search/"),
                "Search",
                matches!(current, CurrentPage::Search),
            ),
        ]
        .concat();
        html.push_str(&sidebar_section("Overview", &overview));
        let namespaces: String = names
            .iter()
            .map(|name| {
                sidebar_item(
                    &link(base, &format!("{name}/")),
                    &escape(&name.to_uppercase()),
                    false,
                )
            })
            .collect();
        html.push_str(&sidebar_section("Namespaces", &namespaces));
        return html;
    };

    let label = escape(&namespace.name.to_uppercase());
    html.push_str(&format!("        <p class=\"sidebar-title\">{label}</p>\n"));

    let overview = [
        sidebar_item(
            &link(base, &format!("{}/properties/", namespace.name)),
            "Properties",
            matches!(current, CurrentPage::PropertiesIndex),
        ),
        sidebar_item(
            &link(base, &format!("{}/types/", namespace.name)),
            "Types",
            matches!(current, CurrentPage::TypesIndex),
        ),
        sidebar_item(
            &link(base, &format!("{}/functions/", namespace.name)),
            "Functions",
            matches!(current, CurrentPage::FunctionsIndex),
        ),
    ]
    .concat();
    html.push_str(&sidebar_section("Overview", &overview));

    // Only the list that contains the current page is shown. This keeps the
    // sidebar short and still marks the current page.
    match current {
        CurrentPage::Property(property_name) => {
            let items: String = namespace
                .properties
                .iter()
                .map(|property| {
                    sidebar_item(
                        &record_path(base, &namespace.name, RecordKind::Property, &property.name),
                        &format!("<code>{}</code>", escape(&property.name)),
                        property.name == *property_name,
                    )
                })
                .collect();
            html.push_str(&sidebar_section("Properties", &items));
        }
        CurrentPage::Type(type_name) => {
            let items: String = namespace
                .types
                .iter()
                .filter(|css_type| has_type_page(namespace, &css_type.name))
                .map(|css_type| {
                    sidebar_item(
                        &record_path(base, &namespace.name, RecordKind::Type, &css_type.name),
                        &format!("<code>{}</code>", escape(&css_type.name)),
                        css_type.name == *type_name,
                    )
                })
                .collect();
            html.push_str(&sidebar_section("Types", &items));
        }
        CurrentPage::Function(function_name) => {
            let items: String = namespace
                .functions
                .iter()
                .map(|function| {
                    sidebar_item(
                        &record_path(base, &namespace.name, RecordKind::Function, &function.name),
                        &format!("<code>{}</code>", escape(&function.name)),
                        function.name == *function_name,
                    )
                })
                .collect();
            html.push_str(&sidebar_section("Functions", &items));
        }
        _ => {}
    }

    html
}

fn sidebar_section(heading: &str, items: &str) -> String {
    if items.is_empty() {
        return String::new();
    }
    format!(
        "        <section class=\"sidebar-section\">\n          <h2>{heading}</h2>\n          <ul class=\"sidebar-list\">\n{items}          </ul>\n        </section>\n"
    )
}

fn sidebar_item(href: &str, label_html: &str, current: bool) -> String {
    if current {
        format!(
            "            <li><a class=\"current\" aria-current=\"page\" href=\"{href}\">{label_html}</a></li>\n"
        )
    } else {
        format!("            <li><a href=\"{href}\">{label_html}</a></li>\n")
    }
}

/// Wrap page content in the shared frame from `site/templates/base.html`.
///
/// `sidebar` is the inner HTML of the left navigation, and `related` is the
/// inner HTML of the right panel (empty when the page has no related items).
fn page(
    base: &str,
    namespaces: &[String],
    sidebar: &str,
    related: &str,
    title: &str,
    description: &str,
    body: &str,
) -> String {
    let nav: String = namespaces
        .iter()
        .map(|name| {
            format!(
                "        <a href=\"{}\">{}</a>\n",
                link(base, &format!("{name}/")),
                escape(&name.to_uppercase())
            )
        })
        .collect();

    let related = if related.is_empty() {
        String::new()
    } else {
        format!(
            "      <aside class=\"site-related\" aria-label=\"Related types\">\n{related}      </aside>\n"
        )
    };

    render(
        BASE_TEMPLATE,
        &[
            ("title", &escape(title)),
            ("description", &escape(description)),
            ("stylesheet", &link(base, "styles.css")),
            ("site_script", &link(base, "site.js")),
            ("home", &link(base, "")),
            ("search", &link(base, "search/")),
            ("nav", &nav),
            ("sidebar", sidebar),
            ("related", &related),
            ("body", body),
        ],
    )
}

/// The namespace overview page. It links to the properties, types, and
/// functions lists of the namespace.
pub fn namespace_page(namespace: &Namespace, names: &[String], base: &str) -> String {
    let label = namespace.name.to_uppercase();
    let property_count = namespace.properties.len();
    let type_count = visible_type_count(namespace);
    let function_count = namespace.functions.len();

    let entries = [
        (
            "Properties",
            property_count,
            "property",
            "properties",
            format!("{}/properties/", namespace.name),
            "All properties in the namespace.",
        ),
        (
            "Types",
            type_count,
            "value type",
            "value types",
            format!("{}/types/", namespace.name),
            "All value types in the namespace.",
        ),
        (
            "Functions",
            function_count,
            "function",
            "functions",
            format!("{}/functions/", namespace.name),
            "All functions in the namespace.",
        ),
    ];

    let mut items = String::new();
    for (title, count, singular, plural, path, description) in entries {
        let noun = if count == 1 { singular } else { plural };
        items.push_str(&format!(
            r#"        <li>
          <p class="property-name"><a href="{href}">{title}</a></p>
          <p class="property-description">{count} {noun} — {description}</p>
        </li>
"#,
            href = link(base, &path),
            title = escape(title),
            description = escape(description),
        ));
    }

    let body = format!(
        r#"      <h1>{label}</h1>
      <p class="lede">{property_count} properties, {type_count} value types, and {function_count} functions in the Orinium Web Compatibility dataset.</p>

      <ul class="property-list">
{items}      </ul>
"#,
    );

    let sidebar = sidebar(
        Some(namespace),
        names,
        &CurrentPage::NamespaceOverview,
        base,
    );
    page(
        base,
        names,
        &sidebar,
        "",
        &format!("OWC — {label}"),
        &format!("{label} compatibility data in the Orinium Web Compatibility dataset."),
        &body,
    )
}

/// The right panel for a property page: the types related to the property.
/// Returns an empty string when the property has no related type.
fn related_types(property: &Property, namespace: &Namespace, base: &str) -> String {
    let related = related_type_names(property);
    if related.is_empty() {
        return String::new();
    }

    let items: String = related
        .iter()
        .map(|name| {
            let target = if has_type_page(namespace, name) {
                type_link(namespace, base, name)
            } else {
                format!(
                    "<span class=\"related-text\"><code>{}</code></span>",
                    escape(name)
                )
            };
            format!("          <li>{target}</li>\n")
        })
        .collect();

    format!(
        "        <h2>Related types</h2>\n        <ul class=\"related-list\">\n{items}        </ul>\n"
    )
}

/// Types related to a property: its `types`, its inline types, and the types
/// of its values.
fn related_type_names(property: &Property) -> Vec<String> {
    let inline_names = property.inline_types.iter().map(|css_type| &css_type.name);
    let value_names = property.values.iter().map(|value| &value.value_type);

    let mut names = Vec::new();
    for name in property.types.iter().chain(inline_names).chain(value_names) {
        if !names.contains(name) {
            names.push(name.clone());
        }
    }
    names
}

/// The top page. It lists the namespaces in the dataset.
pub fn home_page(data: &SiteData, names: &[String], base: &str) -> String {
    let mut items = String::new();
    for namespace in &data.namespaces {
        items.push_str(&format!(
            r#"        <li>
          <p class="property-name"><a href="{href}">{label}</a></p>
          <p class="property-description">{properties} properties and {types} value types.</p>
        </li>
"#,
            href = link(base, &format!("{}/", namespace.name)),
            label = escape(&namespace.name.to_uppercase()),
            properties = namespace.properties.len(),
            types = visible_type_count(namespace),
        ));
    }

    let body = format!(
        r#"      <h1>Orinium Web Compatibility</h1>
      <p class="lede">Compatibility data for the Orinium browser engine, generated from dataset version {version}.</p>

      <ul class="property-list">
{items}      </ul>
"#,
        version = escape(&data.manifest.dataset_version),
    );

    let sidebar = sidebar(None, names, &CurrentPage::Home, base);
    page(
        base,
        names,
        &sidebar,
        "",
        "OWC — Orinium Web Compatibility",
        "Compatibility data for the Orinium browser engine.",
        &body,
    )
}

/// Builds the search index consumed by `search.js`. Record visibility and
/// support labels come from the same Rust helpers as the HTML pages.
fn search_index(data: &SiteData, base: &str) -> Result<String> {
    let mut records = Vec::new();
    for namespace in &data.namespaces {
        for property in &namespace.properties {
            records.push(search_record(
                RecordKind::Property,
                namespace,
                &property.name,
                &property.description,
                property.orinium,
                base,
            ));
        }
        for css_type in &namespace.types {
            if !has_type_page(namespace, &css_type.name) {
                continue;
            }
            records.push(search_record(
                RecordKind::Type,
                namespace,
                &css_type.name,
                &css_type.description,
                css_type.orinium,
                base,
            ));
        }
        for function in &namespace.functions {
            records.push(search_record(
                RecordKind::Function,
                namespace,
                &function.name,
                &function.description,
                function.orinium,
                base,
            ));
        }
    }

    let mut json = serde_json::to_string_pretty(&records).map_err(|error| Error::Serialize {
        message: error.to_string(),
    })?;
    json.push('\n');
    Ok(json)
}

fn search_record(
    kind: RecordKind,
    namespace: &Namespace,
    name: &str,
    description: &str,
    orinium: OriniumSupport,
    base: &str,
) -> serde_json::Value {
    serde_json::json!({
        "kind": kind.record_name(),
        "namespace": namespace.name,
        "name": name,
        "description": description,
        "support": orinium.support.as_str(),
        "support_label": orinium.support.label(),
        "implemented": orinium.implemented,
        "implemented_label": orinium.implemented.map(implemented_label),
        "href": record_path(base, &namespace.name, kind, name),
    })
}

/// The site-wide search page. Results load across every namespace and record
/// kind from the generated search index.
pub fn search_page(names: &[String], base: &str) -> String {
    let support_options: String = [
        SupportStatus::Supported,
        SupportStatus::Partial,
        SupportStatus::NotYet,
        SupportStatus::Unknown,
    ]
    .iter()
    .map(|status| {
        format!(
            "              <option value=\"{}\">{}</option>\n",
            status.as_str(),
            escape(status.label())
        )
    })
    .collect();

    let body = format!(
        r#"      <h1>Search</h1>
      <p class="lede">Search properties, types, and functions across every namespace.</p>

      <form class="search" id="site-search-form" role="search">
        <label for="site-search">Search records</label>
        <input id="site-search" type="search" placeholder="for example: float, calc, color" autocomplete="off" spellcheck="false" />
        <div class="search-filters">
          <label>Kind
            <select id="filter-kind">
              <option value="all">All kinds</option>
              <option value="property">Property</option>
              <option value="type">Type</option>
              <option value="function">Function</option>
            </select>
          </label>
          <label>Implemented
            <select id="filter-implemented">
              <option value="all">Any</option>
              <option value="yes">Implemented</option>
              <option value="no">Not implemented</option>
            </select>
          </label>
          <label>Support
            <select id="filter-support">
              <option value="all">Any status</option>
{support_options}            </select>
          </label>
        </div>
        <div class="search-actions">
          <button type="reset" id="search-reset" hidden>Clear search</button>
        </div>
        <p class="search-status" id="search-status" role="status"></p>
      </form>

      <ul class="property-list" id="search-results"></ul>
      <p class="empty" id="search-empty" hidden>No record matches these conditions.</p>
      <script type="module" src="{script}"></script>
"#,
        support_options = support_options,
        script = link(base, "search.js"),
    );

    let sidebar = sidebar(None, names, &CurrentPage::Search, base);
    page(
        base,
        names,
        &sidebar,
        "",
        "OWC — Search",
        "Search properties, types, and functions in the Orinium Web Compatibility dataset.",
        &body,
    )
}

/// The property list page of one namespace.
pub fn index_page(
    namespace: &Namespace,
    manifest: &Manifest,
    names: &[String],
    base: &str,
) -> String {
    let label = namespace.name.to_uppercase();
    let count = namespace.properties.len();
    let noun = if count == 1 { "property" } else { "properties" };
    let lede = format!(
        "{count} {noun} in dataset version {}.",
        escape(&manifest.dataset_version)
    );

    let mut items = String::new();
    for property in &namespace.properties {
        let href = record_path(base, &namespace.name, RecordKind::Property, &property.name);
        let label_html = format!("<code>{}</code>", escape(&property.name));
        items.push_str(&index_item(
            &href,
            &label_html,
            &implemented_badge(property.orinium.implemented.unwrap_or(false)),
            &property.description,
            "",
        ));
    }

    let body = format!(
        r#"      <h1>{label} properties</h1>
      <p class="lede">{lede}</p>

      <ul class="property-list">
{items}      </ul>

      <p class="dataset-link">
        <a href="{json}">Dataset JSON</a> — generated from the TOML sources.
      </p>
"#,
        json = link(base, &format!("data/{}/properties.json", namespace.name)),
    );

    let sidebar = sidebar(Some(namespace), names, &CurrentPage::PropertiesIndex, base);
    page(
        base,
        names,
        &sidebar,
        "",
        &format!("OWC — {label} properties"),
        &format!("{label} properties in the Orinium Web Compatibility dataset."),
        &body,
    )
}

/// One property detail page.
pub fn property_page(
    property: &Property,
    namespace: &Namespace,
    names: &[String],
    base: &str,
) -> String {
    let label = namespace.name.to_uppercase();
    let types = if property.types.is_empty() {
        String::new()
    } else {
        section(
            "Types",
            &format!(
                "          <ul class=\"record-list\">\n{}          </ul>\n",
                type_links(namespace, base, &property.types)
            ),
        )
    };

    let longhands = if property.longhands.is_empty() {
        String::new()
    } else {
        section(
            "Longhands",
            &format!(
                "          <ul class=\"record-list\">\n{}          </ul>\n",
                longhand_links(property, namespace, base)
            ),
        )
    };

    let body = format!(
        r#"      <nav class="breadcrumb" aria-label="Breadcrumb">
        <a href="{home}">{label} properties</a>
        <span aria-hidden="true">/</span>
        <span>{name}</span>
      </nav>

      <article>
        <h1><code>{name}</code></h1>
        <p class="kind">{label} property</p>
{support_line}        <p class="lede">{description}</p>

        <section>
          <h2>Categories</h2>
{tags}
        </section>

{longhands}{support}{types}        <section>
          <h2>Specifications</h2>
          <ul class="record-list">
{specifications}          </ul>
        </section>
      </article>
"#,
        home = link(base, &format!("{}/properties/", namespace.name)),
        name = escape(&property.name),
        description = escape(&property.description),
        support_line = support_line(property.orinium),
        support = support_table(property, namespace),
        tags = tag_list(&property.categories),
        longhands = longhands,
        specifications = specification_links(&property.specifications),
    );

    let sidebar = sidebar(
        Some(namespace),
        names,
        &CurrentPage::Property(&property.name),
        base,
    );
    let related = related_types(property, namespace, base);
    page(
        base,
        names,
        &sidebar,
        &related,
        &format!("{} — OWC", property.name),
        &property.description,
        &body,
    )
}

/// The type list page of one namespace.
pub fn type_index_page(namespace: &Namespace, names: &[String], base: &str) -> String {
    let label = namespace.name.to_uppercase();
    let mut items = String::new();
    let mut count = 0usize;
    for css_type in &namespace.types {
        if !has_type_page(namespace, &css_type.name) {
            continue;
        }
        let users = type_references(namespace, &css_type.name);
        let href = record_path(base, &namespace.name, RecordKind::Type, &css_type.name);
        items.push_str(&index_item(
            &href,
            &format!("<code>{}</code>", escape(&css_type.syntax)),
            &badge(css_type.orinium.support),
            &css_type.description,
            &users.summary_line(namespace, base, TYPE_EMPTY_USAGE),
        ));
        count += 1;
    }

    let body = format!(
        r#"      <h1>{label} types</h1>
      <p class="lede">{count} value types in the dataset. Each type links to the properties that accept it.</p>

      <ul class="property-list">
{items}      </ul>
"#,
    );

    let sidebar = sidebar(Some(namespace), names, &CurrentPage::TypesIndex, base);
    page(
        base,
        names,
        &sidebar,
        "",
        &format!("OWC — {label} types"),
        &format!("{label} value types in the Orinium Web Compatibility dataset."),
        &body,
    )
}

/// The function list page of one namespace.
pub fn function_index_page(namespace: &Namespace, names: &[String], base: &str) -> String {
    let label = namespace.name.to_uppercase();
    let mut items = String::new();
    let mut count = 0usize;
    for function in &namespace.functions {
        let users = function_references(namespace, &function.name);
        let href = record_path(base, &namespace.name, RecordKind::Function, &function.name);
        items.push_str(&index_item(
            &href,
            &format!("<code>{}</code>", escape(&function.syntax)),
            &badge(function.orinium.support),
            &function.description,
            &users.summary_line(namespace, base, FUNCTION_EMPTY_USAGE),
        ));
        count += 1;
    }

    let body = format!(
        r#"      <h1>{label} functions</h1>
      <p class="lede">{count} functions in the dataset. Each function links to the records that reference it.</p>

      <ul class="property-list">
{items}      </ul>
"#,
    );

    let sidebar = sidebar(Some(namespace), names, &CurrentPage::FunctionsIndex, base);
    page(
        base,
        names,
        &sidebar,
        "",
        &format!("OWC — {label} functions"),
        &format!("{label} functions in the Orinium Web Compatibility dataset."),
        &body,
    )
}

/// One type detail page.
pub fn type_page(
    css_type: &CssType,
    namespace: &Namespace,
    names: &[String],
    base: &str,
) -> String {
    let label = namespace.name.to_uppercase();
    let users = type_references(namespace, &css_type.name);

    let body = format!(
        r#"      <nav class="breadcrumb" aria-label="Breadcrumb">
        <a href="{index}">{label} types</a>
        <span aria-hidden="true">/</span>
        <span>{name}</span>
      </nav>

      <article>
        <h1><code>{syntax}</code></h1>
        <p class="kind">{label} type</p>
{support}
        <p class="lede">{description}</p>
{values}
        <section>
          <h2>Syntax</h2>
          <p class="syntax"><code>{syntax}</code></p>
        </section>

        <section>
          <h2>Used by</h2>
{used_by}
        </section>

        <section>
          <h2>Specifications</h2>
          <ul class="record-list">
{specifications}          </ul>
        </section>
{rev}
      </article>
"#,
        index = link(base, &format!("{}/types/", namespace.name)),
        name = escape(&css_type.name),
        syntax = escape(&css_type.syntax),
        description = escape(&css_type.description),
        support = support_line(css_type.orinium),
        values = type_values_section(css_type, &namespace.name, base),
        used_by = users.section(namespace, base, TYPE_EMPTY_USAGE),
        specifications = specification_links(&css_type.specifications),
        rev = rev_line(&css_type.rev),
    );

    let sidebar = sidebar(
        Some(namespace),
        names,
        &CurrentPage::Type(&css_type.name),
        base,
    );
    page(
        base,
        names,
        &sidebar,
        "",
        &format!("{} — OWC", css_type.name),
        &css_type.description,
        &body,
    )
}

/// Support table for one record: each of its values with its own Orinium status.
fn values_section(
    values: &[PropertyValue],
    fallback: SupportStatus,
    namespace: &str,
    base: &str,
) -> String {
    if values.is_empty() {
        return String::new();
    }

    let mut rows = String::new();
    for value in values {
        let mut cell = badge(value.support);
        if let Some(reason) = &value.reason {
            cell.push_str(&format!(
                " <span class=\"value-reason\">{}</span>",
                escape(reason)
            ));
        }
        let value_cell = if let Some(name) = value.syntax.strip_suffix("()") {
            let href = link(base, &format!("{namespace}/functions/{name}/"));
            format!(
                "<a href=\"{href}\"><code>{}</code></a>",
                escape(&value.syntax)
            )
        } else {
            format!("<code>{}</code>", escape(&value.syntax))
        };
        rows.push_str(&format!(
            "              <tr class=\"grouped\"><th scope=\"row\">{value_cell}</th><td>{cell}</td></tr>\n"
        ));
    }

    let combined = SupportStatus::combine(
        &values
            .iter()
            .map(|value| value.support)
            .collect::<Vec<SupportStatus>>(),
    )
    .unwrap_or(fallback);

    format!(
        r#"        <section>
          <h2>Values</h2>
          <p class="support">{}</p>
          <div class="table-scroll" tabindex="0" role="region" aria-label="Values">
            <table class="support-table">
              <thead>
                <tr><th scope="col">Value</th><th scope="col">Status</th></tr>
              </thead>
              <tbody>
{rows}              </tbody>
            </table>
          </div>
        </section>
"#,
        badge(combined)
    )
}

/// Support table for one type: each of its values with its own Orinium status.
fn type_values_section(css_type: &CssType, namespace: &str, base: &str) -> String {
    values_section(&css_type.values, css_type.orinium.support, namespace, base)
}

/// One function detail page.
pub fn function_page(
    function: &Function,
    namespace: &Namespace,
    names: &[String],
    base: &str,
) -> String {
    let label = namespace.name.to_uppercase();
    let users = function_references(namespace, &function.name);

    let body = format!(
        r#"      <nav class="breadcrumb" aria-label="Breadcrumb">
        <a href="{index}">{label} functions</a>
        <span aria-hidden="true">/</span>
        <span>{name}</span>
      </nav>

      <article>
        <h1><code>{syntax}</code></h1>
        <p class="kind">{label} function</p>
{support}
        <p class="lede">{description}</p>
{values}
        <section>
          <h2>Syntax</h2>
          <p class="syntax"><code>{syntax}</code></p>
        </section>

        <section>
          <h2>Used by</h2>
{used_by}
        </section>

        <section>
          <h2>Specifications</h2>
          <ul class="record-list">
{specifications}          </ul>
        </section>
{rev}
      </article>
"#,
        index = link(base, &format!("{}/functions/", namespace.name)),
        name = escape(&function.name),
        syntax = escape(&function.syntax),
        description = escape(&function.description),
        support = support_line(function.orinium),
        values = values_section(
            &function.values,
            function.orinium.support,
            &namespace.name,
            base
        ),
        used_by = users.section(namespace, base, FUNCTION_EMPTY_USAGE),
        specifications = specification_links(&function.specifications),
        rev = rev_line(&function.rev),
    );

    let sidebar = sidebar(
        Some(namespace),
        names,
        &CurrentPage::Function(&function.name),
        base,
    );
    page(
        base,
        names,
        &sidebar,
        "",
        &format!("{} — OWC", function.name),
        &function.description,
        &body,
    )
}

/// One entry in a Properties, Types or Functions list page.
///
/// `meta` is an optional last line, such as the "Used by" line. It may be
/// empty.
fn index_item(
    href: &str,
    label_html: &str,
    badge_html: &str,
    description: &str,
    meta: &str,
) -> String {
    let meta = if meta.is_empty() {
        String::new()
    } else {
        format!("          <div class=\"usage\">{meta}</div>\n")
    };
    format!(
        r#"        <li>
          <p class="property-name"><a href="{href}">{label_html}</a> {badge_html}</p>
          <p class="property-description">{description}</p>
{meta}        </li>
"#,
        description = escape(description),
    )
}

fn tag_list(values: &[String]) -> String {
    if values.is_empty() {
        return String::new();
    }

    let items: String = values
        .iter()
        .map(|value| format!("<li>{}</li>", escape(value)))
        .collect();

    format!("          <ul class=\"tags\">{items}</ul>\n")
}

/// Whether a type has a page of its own. Inline-only types and internal
/// types do not have a page.
fn has_type_page(namespace: &Namespace, name: &str) -> bool {
    if name == "case" {
        return false;
    }
    !namespace.properties.iter().any(|property| {
        property
            .inline_types
            .iter()
            .any(|css_type| css_type.name == name)
    })
}

fn visible_type_count(namespace: &Namespace) -> usize {
    namespace
        .types
        .iter()
        .filter(|css_type| has_type_page(namespace, &css_type.name))
        .count()
}

fn longhand_links(property: &Property, namespace: &Namespace, base: &str) -> String {
    property
        .longhands
        .iter()
        .map(|name| {
            let longhand = namespace
                .properties
                .iter()
                .find(|other| other.name == *name);
            let target = match longhand {
                Some(_) => record_link(base, &namespace.name, RecordKind::Property, name),
                None => format!("<code>{}</code>", escape(name)),
            };
            let implemented = longhand
                .map(|other| implemented_badge(other.orinium.implemented.unwrap_or(false)))
                .unwrap_or_default();
            if implemented.is_empty() {
                format!("            <li>{target}</li>\n")
            } else {
                format!("            <li>{target} {implemented}</li>\n")
            }
        })
        .collect()
}

fn type_links(namespace: &Namespace, base: &str, names: &[String]) -> String {
    names
        .iter()
        .map(|name| {
            format!(
                "            <li>{}</li>\n",
                type_link(namespace, base, name)
            )
        })
        .collect()
}

fn specification_links(specifications: &[Specification]) -> String {
    specifications
        .iter()
        .map(|specification| {
            format!(
                "            <li><a href=\"{}\" rel=\"noreferrer\">{}</a></li>\n",
                escape(&specification.url),
                escape(&specification.name)
            )
        })
        .collect()
}

/// Support table for one property: the property itself, then each value and
/// type it accepts, each with its own Orinium status.
fn support_table(property: &Property, namespace: &Namespace) -> String {
    let mut rows = format!(
        "              <tr><th scope=\"row\"><code>{}</code></th><td>{}</td></tr>\n",
        escape(&property.name),
        badge(property.orinium.support)
    );

    // Groups keep the order in which they first appear.
    let mut groups: Vec<&str> = Vec::new();
    for value in &property.values {
        let name = value.value_type.as_str();
        if !groups.contains(&name) {
            groups.push(name);
        }
    }

    for group in &groups {
        let Some(css_type) = namespace.types.iter().find(|item| item.name == *group) else {
            continue;
        };

        let members: Vec<&PropertyValue> = property
            .values
            .iter()
            .filter(|value| value.value_type == *group)
            .collect();

        // The group heading shows the combined status of its values. The
        // status in the type file is only the fallback.
        let statuses: Vec<SupportStatus> = members.iter().map(|value| value.support).collect();
        let status = SupportStatus::combine(&statuses).unwrap_or(css_type.orinium.support);

        rows.push_str(&format!(
            "              <tr class=\"group-row\"><th colspan=\"2\" scope=\"rowgroup\"><code>{}</code> {}</th></tr>\n",
            escape(&css_type.syntax),
            badge(status)
        ));

        for value in members {
            rows.push_str(&value_row(property, value));
        }
    }

    for name in &property.types {
        // A type already shown as a group of its values is not repeated here.
        if groups.contains(&name.as_str()) {
            continue;
        }
        let Some(css_type) = namespace.types.iter().find(|item| item.name == *name) else {
            continue;
        };
        rows.push_str(&format!(
            "              <tr><th scope=\"row\"><code>{}</code></th><td>{}</td></tr>\n",
            escape(&css_type.syntax),
            badge(css_type.orinium.support)
        ));
    }

    format!(
        r#"        <section>
          <h2>Orinium support</h2>
          <div class="table-scroll" tabindex="0" role="region" aria-label="Orinium support">
            <table class="support-table">
              <thead>
                <tr><th scope="col">Item</th><th scope="col">Status</th></tr>
              </thead>
              <tbody>
{rows}              </tbody>
            </table>
          </div>
        </section>

"#
    )
}

fn value_row(property: &Property, value: &PropertyValue) -> String {
    let mut cell = badge(value.support);
    if let Some(reason) = &value.reason {
        cell.push_str(&format!(
            " <span class=\"value-reason\">{}</span>",
            escape(reason)
        ));
    }

    format!(
        "              <tr class=\"grouped\"><th scope=\"row\"><code>{}: {}</code></th><td>{cell}</td></tr>\n",
        escape(&property.name),
        escape(&value.syntax)
    )
}

fn badge(support: SupportStatus) -> String {
    format!(
        "<span class=\"badge {}\">{}</span>",
        support.as_str(),
        support.label()
    )
}

fn implemented_badge(implemented: bool) -> String {
    let class = if implemented { "supported" } else { "not-yet" };
    format!(
        "<span class=\"badge {class}\">{}</span>",
        implemented_label(implemented)
    )
}

fn support_line(orinium: OriniumSupport) -> String {
    match orinium.implemented {
        Some(implemented) => format!(
            "        <p class=\"support\">{} in Orinium · Values: {}</p>\n",
            implemented_badge(implemented),
            badge(orinium.support)
        ),
        None => format!(
            "        <p class=\"support\">{} in Orinium</p>\n",
            badge(orinium.support)
        ),
    }
}

fn rev_line(rev: &Option<String>) -> String {
    match rev {
        Some(rev) => format!(
            "        <p class=\"rev\">Last confirmed: <code>{}</code></p>\n",
            escape(rev)
        ),
        None => String::new(),
    }
}

fn section(heading: &str, content: &str) -> String {
    format!("        <section>\n          <h2>{heading}</h2>\n{content}        </section>\n\n")
}

/// Properties that use a type, either through `types` or through the `type`
/// of one of their values.
fn property_uses_type(property: &Property, name: &str) -> bool {
    property.types.iter().any(|value| value == name)
        || property.values.iter().any(|value| value.value_type == name)
}

fn type_references<'a>(namespace: &'a Namespace, name: &str) -> References<'a> {
    References {
        functions: Vec::new(),
        types: Vec::new(),
        properties: namespace
            .properties
            .iter()
            .filter(|property| property_uses_type(property, name))
            .map(|property| property.name.as_str())
            .collect(),
    }
}

fn references_function(values: &[PropertyValue], name: &str) -> bool {
    values
        .iter()
        .any(|value| value.syntax.strip_suffix("()") == Some(name))
}

/// Records that reference one function: properties directly, plus types and
/// functions whose values name it as `name()`.
fn function_references<'a>(namespace: &'a Namespace, name: &str) -> References<'a> {
    References {
        functions: namespace
            .functions
            .iter()
            .filter(|function| function.name != name && references_function(&function.values, name))
            .map(|function| function.name.as_str())
            .collect(),
        types: namespace
            .types
            .iter()
            .filter(|css_type| references_function(&css_type.values, name))
            .map(|css_type| css_type.name.as_str())
            .collect(),
        properties: namespace
            .properties
            .iter()
            .filter(|property| {
                property_uses_type(property, name) || references_function(&property.values, name)
            })
            .map(|property| property.name.as_str())
            .collect(),
    }
}

#[derive(Debug, Clone, Copy)]
enum RecordKind {
    Function,
    Type,
    Property,
}

impl RecordKind {
    fn record_name(self) -> &'static str {
        match self {
            Self::Function => "function",
            Self::Type => "type",
            Self::Property => "property",
        }
    }

    fn collection(self) -> &'static str {
        match self {
            Self::Function => "functions",
            Self::Type => "types",
            Self::Property => "properties",
        }
    }

    fn heading(self) -> &'static str {
        match self {
            Self::Function => "Functions",
            Self::Type => "Types",
            Self::Property => "Properties",
        }
    }
}

/// Named references to one record, grouped by record kind.
struct References<'a> {
    functions: Vec<&'a str>,
    types: Vec<&'a str>,
    properties: Vec<&'a str>,
}

impl<'a> References<'a> {
    fn groups(&self) -> [(RecordKind, &[&'a str]); 3] {
        [
            (RecordKind::Function, &self.functions),
            (RecordKind::Type, &self.types),
            (RecordKind::Property, &self.properties),
        ]
    }

    fn len(&self) -> usize {
        self.functions.len() + self.types.len() + self.properties.len()
    }

    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn link(kind: RecordKind, name: &str, namespace: &Namespace, base: &str) -> String {
        match kind {
            RecordKind::Type => type_link(namespace, base, name),
            _ => record_link(base, &namespace.name, kind, name),
        }
    }

    fn summary_line(&self, namespace: &Namespace, base: &str, empty_message: &str) -> String {
        match self.len() {
            0 => empty_message.to_string(),
            1 => {
                let (kind, name) = self
                    .groups()
                    .into_iter()
                    .find_map(|(kind, names)| names.first().map(|name| (kind, *name)))
                    .expect("a reference must exist when the count is one");
                format!("Used by {}", Self::link(kind, name, namespace, base))
            }
            _ => {
                let mut parts = Vec::new();
                let mut items = String::new();
                for (kind, names) in self.groups() {
                    if names.is_empty() {
                        continue;
                    }
                    parts.push(count_label(
                        names.len(),
                        kind.record_name(),
                        kind.collection(),
                    ));
                    for name in names {
                        items.push_str(&format!(
                            "<li>{}</li>",
                            Self::link(kind, name, namespace, base)
                        ));
                    }
                }
                format!(
                    "<details class=\"usage-details\"><summary>Used by {}</summary><ul class=\"record-list\">{items}</ul></details>",
                    parts.join(", ")
                )
            }
        }
    }

    fn section(&self, namespace: &Namespace, base: &str, empty_message: &str) -> String {
        if self.is_empty() {
            return format!("          <p class=\"empty\">{empty_message}</p>\n");
        }

        let mut html = String::new();
        for (kind, names) in self.groups() {
            if names.is_empty() {
                continue;
            }
            let items: String = names
                .iter()
                .map(|name| {
                    format!(
                        "            <li>{}</li>\n",
                        Self::link(kind, name, namespace, base)
                    )
                })
                .collect();
            html.push_str(&format!(
                "          <h3>{}</h3>\n          <ul class=\"record-list\">\n{items}          </ul>\n",
                kind.heading()
            ));
        }
        html
    }
}

fn count_label(count: usize, singular: &str, plural: &str) -> String {
    if count == 1 {
        format!("1 {singular}")
    } else {
        format!("{count} {plural}")
    }
}

fn record_path(base: &str, namespace: &str, kind: RecordKind, name: &str) -> String {
    let base = base.trim_end_matches('/');
    format!("{base}/{namespace}/{}/{name}/", kind.collection())
}

fn record_link(base: &str, namespace: &str, kind: RecordKind, name: &str) -> String {
    format!(
        "<a href=\"{}\"><code>{}</code></a>",
        escape(&record_path(base, namespace, kind, name)),
        escape(name)
    )
}

fn type_link(namespace: &Namespace, base: &str, name: &str) -> String {
    if has_type_page(namespace, name) {
        record_link(base, &namespace.name, RecordKind::Type, name)
    } else {
        format!("<code>{}</code>", escape(name))
    }
}

fn implemented_label(implemented: bool) -> &'static str {
    if implemented {
        "Implemented"
    } else {
        "Not implemented"
    }
}

const TYPE_EMPTY_USAGE: &str = "No property in the dataset uses it.";
const FUNCTION_EMPTY_USAGE: &str = "No record in the dataset references it.";

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    use owc_core::{
        Kind, Manifest, NamespaceCounts, OriniumSupport, PropertyValue, Specification,
        SupportStatus,
    };

    use super::*;

    fn dataset() -> SiteData {
        let mut namespaces = BTreeMap::new();
        namespaces.insert(
            "css".to_string(),
            NamespaceCounts {
                property_count: 1,
                type_count: 2,
                function_count: 0,
            },
        );

        SiteData {
            manifest: Manifest::new(
                &owc_core::DatasetMetadata {
                    name: "OWC test".to_string(),
                    version: "0.1.0".to_string(),
                    schema_version: "0.2.0".to_string(),
                    description: "Test dataset.".to_string(),
                },
                namespaces,
            ),
            namespaces: vec![Namespace::new(
                "css",
                vec![Property {
                    name: "display".to_string(),
                    description: "Specifies <display> & more.".to_string(),
                    categories: vec!["layout".to_string()],
                    longhands: Vec::new(),
                    values: vec![
                        PropertyValue {
                            syntax: "block flow".to_string(),
                            support: SupportStatus::Supported,
                            reason: None,
                            value_type: "display-legacy".to_string(),
                        },
                        PropertyValue {
                            syntax: "grid".to_string(),
                            support: SupportStatus::Partial,
                            reason: Some("Grid layout is not implemented yet.".to_string()),
                            value_type: "display-legacy".to_string(),
                        },
                        PropertyValue {
                            syntax: "flow-root".to_string(),
                            support: SupportStatus::Partial,
                            reason: None,
                            value_type: "display-legacy".to_string(),
                        },
                    ],
                    types: vec!["length".to_string()],
                    inline_types: Vec::new(),
                    specifications: vec![Specification {
                        name: "CSS Display Module Level 3".to_string(),
                        url: "https://www.w3.org/TR/css-display-3/".to_string(),
                    }],
                    rev: None,
                    orinium: OriniumSupport::new(SupportStatus::Supported),
                }],
                vec![
                    CssType {
                        name: "display-legacy".to_string(),
                        kind: Kind::Type,
                        description: "A grouped display value.".to_string(),
                        syntax: "<display-legacy>".to_string(),
                        values: Vec::new(),
                        specifications: Vec::new(),
                        rev: None,
                        orinium: OriniumSupport::new(SupportStatus::Supported),
                    },
                    CssType {
                        name: "length".to_string(),
                        kind: Kind::Type,
                        description: "A distance.".to_string(),
                        syntax: "<length>".to_string(),
                        values: Vec::new(),
                        specifications: Vec::new(),
                        rev: None,
                        orinium: OriniumSupport::new(SupportStatus::Supported),
                    },
                ],
                Vec::new(),
            )],
        }
    }

    fn css(data: &SiteData) -> &Namespace {
        &data.namespaces[0]
    }

    fn names(data: &SiteData) -> Vec<String> {
        data.namespaces
            .iter()
            .map(|namespace| namespace.name.clone())
            .collect()
    }

    fn length_type(namespace: &Namespace) -> &CssType {
        namespace
            .types
            .iter()
            .find(|item| item.name == "length")
            .expect("length type must exist")
    }

    #[test]
    fn home_page_links_to_each_namespace() {
        let data = dataset();
        let html = home_page(&data, &names(&data), "/owc");

        assert!(html.contains(r#"href="/owc/css/""#));
        assert!(html.contains("1 properties and 2 value types."));
    }

    #[test]
    fn navigation_lists_every_namespace() {
        let html = page(
            "/owc",
            &["css".to_string(), "js".to_string()],
            "            <p>Sidebar</p>\n",
            "",
            "OWC",
            "Test page.",
            "      <p>Body</p>\n",
        );

        assert!(html.contains(r#"href="/owc/css/""#));
        assert!(html.contains(r#"href="/owc/js/""#));
        assert!(html.contains("<p>Sidebar</p>"));
        assert!(html.contains(r#"<nav class="site-sidebar""#));
        assert!(html.contains(r#"class="header-search" action="/owc/search/""#));
        assert!(html.contains(r#"id="main-content""#));
    }

    #[test]
    fn index_page_links_with_the_base_path() {
        let data = dataset();
        let html = index_page(css(&data), &data.manifest, &names(&data), "/owc");

        assert!(html.contains(r#"href="/owc/css/properties/display/""#));
        assert!(html.contains(r#"href="/owc/styles.css""#));
        assert!(html.contains("1 property in dataset version 0.1.0."));
        assert!(!html.contains("property-search"));
        assert!(!html.contains("app.js"));
    }

    #[test]
    fn pages_escape_dataset_text() {
        let data = dataset();
        let html = property_page(&css(&data).properties[0], css(&data), &names(&data), "/");

        assert!(html.contains("Specifies &lt;display&gt; &amp; more."));
        assert!(!html.contains("<display>"));
    }

    #[test]
    fn group_status_comes_from_its_values() {
        let data = dataset();
        let html = property_page(&css(&data).properties[0], css(&data), &names(&data), "/");

        let group_row = html
            .lines()
            .find(|line| line.contains("group-row"))
            .expect("group row must exist");

        // The type file says supported, but one value is partial.
        assert!(group_row.contains("badge partial"), "{group_row}");
        assert!(!group_row.contains("badge supported"), "{group_row}");
    }

    #[test]
    fn property_page_shows_type_links() {
        let data = dataset();
        let html = property_page(&css(&data).properties[0], css(&data), &names(&data), "/owc");

        assert!(html.contains(r#"href="/owc/css/types/length/""#));
        assert!(html.contains("CSS Display Module Level 3"));
    }

    #[test]
    fn property_page_lists_related_types_on_the_right_and_marks_current_page() {
        let data = dataset();
        let html = property_page(&css(&data).properties[0], css(&data), &names(&data), "/owc");
        assert!(html.contains(r#"<nav class="site-sidebar""#));
        assert!(html.contains(r#"<aside class="site-related" aria-label="Related types">"#));
        assert!(html.contains("<h2>Related types</h2>"));
        assert!(
            html.contains(r#"<a class="current" aria-current="page" href="/owc/css/properties/display/"><code>display</code></a>"#),
            "{html}"
        );
        assert!(html.contains(r#"href="/owc/css/types/length/""#));
    }

    #[test]
    fn type_sidebar_marks_current_type_and_uses_base_path() {
        let data = dataset();
        let html = type_page(length_type(css(&data)), css(&data), &names(&data), "/owc");
        assert!(
            html.contains(r#"<a class="current" aria-current="page" href="/owc/css/types/length/"><code>length</code></a>"#),
            "{html}"
        );
        assert!(html.contains(r#"href="/owc/css/properties/display/""#));
    }

    #[test]
    fn home_sidebar_lists_namespaces() {
        let data = dataset();
        let html = home_page(&data, &names(&data), "/owc");
        assert!(html.contains("<h2>Namespaces</h2>"));
        assert!(html.contains(r#"<a class="current" aria-current="page" href="/owc/">Home</a>"#));
        assert!(html.contains(r#"href="/owc/css/""#));
    }

    #[test]
    fn pages_show_orinium_support() {
        let data = dataset();
        let html = property_page(&css(&data).properties[0], css(&data), &names(&data), "/");

        assert!(html.contains("<h2>Orinium support</h2>"));
        assert!(html.contains("<th scope=\"row\"><code>display</code></th>"));
        assert!(html.contains("<th scope=\"row\"><code>display: block flow</code></th>"));
        assert!(html.contains("Grid layout is not implemented yet."));
        assert!(html.contains("class=\"badge partial\""));
        assert!(html.contains("class=\"group-row\""));
        assert!(html.contains("<code>&lt;display-legacy&gt;</code>"));
        assert!(html.contains("<th scope=\"row\"><code>&lt;length&gt;</code></th>"));
        assert!(
            type_page(length_type(css(&data)), css(&data), &names(&data), "/")
                .contains("Supported</span> in Orinium")
        );
    }

    #[test]
    fn type_is_not_duplicated_when_it_has_values_and_is_listed_in_types() {
        let color_type = CssType {
            name: "color".to_string(),
            kind: Kind::Type,
            description: "A color value.".to_string(),
            syntax: "<color>".to_string(),
            values: Vec::new(),
            specifications: Vec::new(),
            rev: None,
            orinium: OriniumSupport::new(SupportStatus::Supported),
        };
        let property = Property {
            name: "color".to_string(),
            description: "Sets the foreground color.".to_string(),
            categories: Vec::new(),
            longhands: Vec::new(),
            values: vec![PropertyValue {
                syntax: "currentColor".to_string(),
                support: SupportStatus::Supported,
                reason: None,
                value_type: "color".to_string(),
            }],
            types: vec!["color".to_string()],
            inline_types: Vec::new(),
            specifications: Vec::new(),
            rev: None,
            orinium: OriniumSupport::new(SupportStatus::Supported),
        };
        let namespace = Namespace::new("css", vec![property], vec![color_type], Vec::new());
        let names = vec!["css".to_string()];
        let html = property_page(&namespace.properties[0], &namespace, &names, "/");

        let count = html.matches("&lt;color&gt;").count();
        assert_eq!(count, 1, "the <color> type must appear only once: {html}");
    }

    #[test]
    fn not_yet_records_get_a_red_badge() {
        let mut data = dataset();
        data.namespaces[0].properties[0].orinium = OriniumSupport::new(SupportStatus::NotYet);
        let html = property_page(&css(&data).properties[0], css(&data), &names(&data), "/");

        assert!(html.contains("badge not-yet\">Not yet"));
    }

    #[test]
    fn type_page_lists_using_properties() {
        let data = dataset();
        let html = type_page(length_type(css(&data)), css(&data), &names(&data), "/owc");

        assert!(html.contains("<h2>Used by</h2>"));
        assert!(html.contains(r#"href="/owc/css/properties/display/""#));
    }

    #[test]
    fn type_page_lists_properties_whose_values_use_the_type() {
        let data = dataset();
        let namespace = css(&data);
        let css_type = namespace
            .types
            .iter()
            .find(|item| item.name == "display-legacy")
            .expect("display-legacy type must exist");
        let html = type_page(css_type, namespace, &names(&data), "/owc");

        assert!(
            !html.contains("No property in the dataset uses it."),
            "{html}"
        );
        assert!(html.contains(r#"href="/owc/css/properties/display/""#));
    }

    #[test]
    fn type_page_shows_the_syntax() {
        let data = dataset();
        let html = type_page(length_type(css(&data)), css(&data), &names(&data), "/");

        assert!(html.contains("<code>&lt;length&gt;</code>"));
    }

    #[test]
    fn type_page_shows_each_value_with_its_support() {
        let css_type = CssType {
            name: "display-legacy".to_string(),
            kind: Kind::Type,
            description: "A grouped display value.".to_string(),
            syntax: "<display-legacy>".to_string(),
            values: vec![
                PropertyValue {
                    syntax: "inline-block".to_string(),
                    support: SupportStatus::Supported,
                    reason: None,
                    value_type: "display-legacy".to_string(),
                },
                PropertyValue {
                    syntax: "inline-table".to_string(),
                    support: SupportStatus::NotYet,
                    reason: None,
                    value_type: "display-legacy".to_string(),
                },
            ],
            specifications: Vec::new(),
            rev: None,
            orinium: OriniumSupport::new(SupportStatus::Supported),
        };
        let namespace = Namespace::new("css", Vec::new(), vec![css_type.clone()], Vec::new());
        let names = vec!["css".to_string()];
        let html = type_page(&namespace.types[0], &namespace, &names, "/");

        assert!(html.contains("<h2>Values</h2>"));
        assert!(html.contains("<th scope=\"row\"><code>inline-block</code></th>"));
        assert!(html.contains("<th scope=\"row\"><code>inline-table</code></th>"));
        assert!(html.contains("class=\"badge not-yet\">Not yet"));
        assert!(!html.contains("<th scope=\"row\"><code>display-legacy</code></th>"));
    }

    #[test]
    fn rev_line_shows_revision_when_present() {
        assert!(rev_line(&Some("abc123".to_string())).contains("abc123"));
        assert!(rev_line(&Some("abc123".to_string())).contains("Last confirmed:"));
    }

    #[test]
    fn rev_line_omits_when_absent() {
        assert!(rev_line(&None).is_empty());
    }

    #[test]
    fn inline_type_has_no_page_and_is_not_listed() {
        let mut data = dataset();
        let inline_type = CssType {
            name: "flex".to_string(),
            kind: Kind::Type,
            description: "A flex value.".to_string(),
            syntax: "<flex>".to_string(),
            values: Vec::new(),
            specifications: Vec::new(),
            rev: None,
            orinium: OriniumSupport::new(SupportStatus::Supported),
        };
        data.namespaces[0].properties[0]
            .inline_types
            .push(inline_type.clone());
        data.namespaces[0].properties[0]
            .types
            .push("flex".to_string());
        data.namespaces[0].types.push(inline_type);

        let namespace = css(&data);
        let index = type_index_page(namespace, &names(&data), "/owc");
        assert!(!index.contains("types/flex/"), "{index}");
        assert!(!index.contains("&lt;flex&gt;"), "{index}");
        assert!(index.contains("2 value types"), "{index}");

        let home = home_page(&data, &names(&data), "/owc");
        assert!(home.contains("1 properties and 2 value types."), "{home}");

        let property = property_page(&namespace.properties[0], namespace, &names(&data), "/owc");
        assert!(!property.contains("/types/flex/"), "{property}");
        assert!(
            property.contains("<li><code>flex</code></li>"),
            "{property}"
        );

        let out = std::env::temp_dir().join(format!("owc-site-inline-{}", std::process::id()));
        std::fs::remove_dir_all(&out).ok();
        write_pages(&data, "/owc", &out).expect("pages must be written");
        assert!(!out.join("css/types/flex/index.html").exists());
        assert!(out.join("css/types/length/index.html").is_file());
        std::fs::remove_dir_all(&out).ok();
    }

    #[test]
    fn writes_one_page_per_record() {
        let data = dataset();
        let out = std::env::temp_dir().join(format!("owc-site-test-{}", std::process::id()));
        std::fs::remove_dir_all(&out).ok();

        write_pages(&data, "/owc", &out).expect("pages must be written");

        let pages = [
            "index.html",
            "search/index.html",
            "search-index.json",
            "css/index.html",
            "css/properties/index.html",
            "css/properties/display/index.html",
            "css/types/index.html",
            "css/types/length/index.html",
        ];
        for page in pages {
            let path: PathBuf = out.join(page);
            assert!(path.is_file(), "missing {}", path.display());
        }

        let overview = std::fs::read_to_string(out.join("css/index.html")).unwrap();
        assert!(overview.contains(r#"href="/owc/css/properties/""#));
        assert!(overview.contains(r#"href="/owc/css/types/""#));
        assert!(overview.contains(r#"href="/owc/css/functions/""#));

        std::fs::remove_dir_all(&out).ok();
    }

    #[test]
    fn search_page_has_controls_filters_and_script() {
        let data = dataset();
        let html = search_page(&names(&data), "/owc");

        assert!(html.contains("<h1>Search</h1>"));
        assert!(html.contains(r#"id="site-search-form""#));
        assert!(html.contains(r#"id="filter-kind""#));
        assert!(html.contains(r#"id="filter-implemented""#));
        assert!(html.contains(r#"id="filter-support""#));
        for status in ["supported", "partial", "not-yet", "unknown"] {
            assert!(
                html.contains(&format!(r#"<option value="{status}">"#)),
                "missing support option {status}: {html}"
            );
        }
        assert!(html.contains(r#"id="search-reset""#));
        assert!(html.contains(r#"src="/owc/search.js""#));
    }

    #[test]
    fn search_index_lists_visible_records_with_rust_labels() {
        let mut data = dataset();
        data.namespaces[0].properties[0].orinium.implemented = Some(true);
        let extra_type = CssType {
            name: "case".to_string(),
            kind: Kind::Type,
            description: "An internal type.".to_string(),
            syntax: "<case>".to_string(),
            values: Vec::new(),
            specifications: Vec::new(),
            rev: None,
            orinium: OriniumSupport::new(SupportStatus::Supported),
        };
        let inline_type = CssType {
            name: "flex".to_string(),
            kind: Kind::Type,
            description: "An inline type.".to_string(),
            syntax: "<flex>".to_string(),
            values: Vec::new(),
            specifications: Vec::new(),
            rev: None,
            orinium: OriniumSupport::new(SupportStatus::Supported),
        };
        data.namespaces[0].types.push(extra_type);
        data.namespaces[0].types.push(inline_type.clone());
        data.namespaces[0].properties[0]
            .inline_types
            .push(inline_type);

        let json = search_index(&data, "/owc").expect("search index must build");

        assert!(json.contains(r#""name": "display""#));
        assert!(json.contains(r#""support_label": "Supported""#));
        assert!(json.contains(r#""implemented_label": "Implemented""#));
        assert!(json.contains(r#""href": "/owc/css/properties/display/""#));
        assert!(json.contains(r#""kind": "type""#));
        assert!(json.contains(r#""href": "/owc/css/types/length/""#));
        assert!(!json.contains(r#""name": "case""#));
        assert!(!json.contains(r#""name": "flex""#));
    }
}
