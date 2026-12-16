// Site-wide search across every namespace and every record kind.
const form = document.querySelector('#site-search-form');
const input = document.querySelector('#site-search');
const kindSelect = document.querySelector('#filter-kind');
const implementedSelect = document.querySelector('#filter-implemented');
const supportSelect = document.querySelector('#filter-support');
const status = document.querySelector('#search-status');
const empty = document.querySelector('#search-empty');
const list = document.querySelector('#search-results');

const SUPPORT_LABELS = {
  supported: 'Supported',
  partial: 'Partial',
  'not-yet': 'Not yet',
  unknown: 'Unknown',
};

async function fetchJson(url) {
  const response = await fetch(url);
  if (!response.ok) {
    throw new Error(`failed to load ${url} (${response.status})`);
  }
  return response.json();
}

function badge(text, className) {
  const span = document.createElement('span');
  span.className = className ? `badge ${className}` : 'badge';
  span.textContent = text;
  return span;
}

function recordSupport(record) {
  return record.orinium?.support ?? 'unknown';
}

async function loadRecords() {
  const dataRoot = new URL('../data/', document.baseURI);
  const manifest = await fetchJson(new URL('manifest.json', dataRoot));
  const namespaces = Object.keys(manifest.namespaces ?? {});
  const records = [];

  const loaded = await Promise.all(
    namespaces.map(async (namespace) => {
      const [properties, types, functions] = await Promise.all([
        fetchJson(new URL(`${namespace}/properties.json`, dataRoot)),
        fetchJson(new URL(`${namespace}/types.json`, dataRoot)),
        fetchJson(new URL(`${namespace}/functions.json`, dataRoot)),
      ]);
      return { namespace, properties, types, functions };
    })
  );

  for (const { namespace, properties, types, functions } of loaded) {
    const inlineTypes = new Set();
    for (const property of properties) {
      for (const inline of property.inline_types ?? []) {
        inlineTypes.add(inline.name);
      }
    }

    for (const property of properties) {
      records.push({
        kind: 'property',
        namespace,
        name: property.name,
        description: property.description ?? '',
        support: recordSupport(property),
        implemented: property.orinium?.implemented,
        href: `../${encodeURIComponent(namespace)}/properties/${encodeURIComponent(property.name)}/`,
      });
    }

    for (const cssType of types) {
      if (cssType.name === 'case' || inlineTypes.has(cssType.name)) {
        continue;
      }
      records.push({
        kind: 'type',
        namespace,
        name: cssType.name,
        description: cssType.description ?? '',
        support: recordSupport(cssType),
        implemented: cssType.orinium?.implemented,
        href: `../${encodeURIComponent(namespace)}/types/${encodeURIComponent(cssType.name)}/`,
      });
    }

    for (const fn of functions) {
      records.push({
        kind: 'function',
        namespace,
        name: fn.name,
        description: fn.description ?? '',
        support: recordSupport(fn),
        implemented: fn.orinium?.implemented,
        href: `../${encodeURIComponent(namespace)}/functions/${encodeURIComponent(fn.name)}/`,
      });
    }
  }

  return records;
}

function createItem(record) {
  const item = document.createElement('li');

  const heading = document.createElement('p');
  heading.className = 'property-name';
  const link = document.createElement('a');
  link.href = record.href;
  const code = document.createElement('code');
  code.textContent = record.name;
  link.append(code);
  heading.append(link, ' ', badge(record.kind));
  heading.append(' ', badge(SUPPORT_LABELS[record.support] ?? record.support, record.support));
  if (typeof record.implemented === 'boolean') {
    heading.append(
      ' ',
      badge(
        record.implemented ? 'Implemented' : 'Not implemented',
        record.implemented ? 'supported' : 'not-yet'
      )
    );
  }
  item.append(heading);

  const description = document.createElement('p');
  description.className = 'property-description';
  description.textContent = record.description;
  item.append(description);

  const meta = document.createElement('p');
  meta.className = 'usage';
  meta.textContent = `${record.namespace.toUpperCase()} ${record.kind}`;
  item.append(meta);

  return item;
}

let records = [];

function update() {
  if (!form || !input || !status || !empty || !list) {
    return;
  }

  const query = input.value.trim().toLowerCase();
  const kind = kindSelect?.value ?? 'all';
  const implemented = implementedSelect?.value ?? 'all';
  const support = supportSelect?.value ?? 'all';

  const matches = records.filter((record) => {
    if (kind !== 'all' && record.kind !== kind) return false;
    if (implemented === 'yes' && record.implemented !== true) return false;
    if (implemented === 'no' && record.implemented !== false) return false;
    if (support !== 'all' && record.support !== support) return false;
    if (!query) return true;
    const haystack =
      `${record.name} ${record.description} ${record.namespace} ${record.kind}`.toLowerCase();
    return haystack.includes(query);
  });

  list.replaceChildren(...matches.map(createItem));
  const filtered = query || kind !== 'all' || implemented !== 'all' || support !== 'all';
  status.textContent = filtered
    ? `${matches.length} of ${records.length} records match.`
    : `${records.length} records.`;
  empty.hidden = matches.length !== 0;
}

if (form && input && status && empty && list) {
  input.addEventListener('input', update);
  for (const select of [kindSelect, implementedSelect, supportSelect]) {
    select?.addEventListener('change', update);
  }
  form.addEventListener('submit', (event) => {
    event.preventDefault();
    update();
  });

  try {
    records = await loadRecords();
    update();
  } catch (error) {
    status.textContent = 'Could not load search data.';
    console.error(error);
  }
}
