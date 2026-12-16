// Site-wide search across every namespace and every record kind.
// The index, record visibility, and support labels come from Rust.
const form = document.querySelector('#site-search-form');
const input = document.querySelector('#site-search');
const kindSelect = document.querySelector('#filter-kind');
const implementedSelect = document.querySelector('#filter-implemented');
const supportSelect = document.querySelector('#filter-support');
const status = document.querySelector('#search-status');
const empty = document.querySelector('#search-empty');
const list = document.querySelector('#search-results');

async function loadRecords() {
  const url = new URL('../search-index.json', document.baseURI);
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
  heading.append(' ', badge(record.support_label, record.support));
  if (record.implemented_label) {
    heading.append(
      ' ',
      badge(record.implemented_label, record.implemented ? 'supported' : 'not-yet')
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
