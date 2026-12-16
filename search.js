// Site-wide search across every namespace and every record kind.
// The index, record visibility, and support labels come from Rust.
const form = document.querySelector('#site-search-form');
const input = document.querySelector('#site-search');
const kindSelect = document.querySelector('#filter-kind');
const implementedSelect = document.querySelector('#filter-implemented');
const supportSelect = document.querySelector('#filter-support');
const resetButton = document.querySelector('#search-reset');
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

function optionValue(select, value) {
  if (!select) return 'all';
  return Array.from(select.options).some((option) => option.value === value)
    ? value
    : 'all';
}

function readParams() {
  const params = new URLSearchParams(window.location.search);
  if (input) input.value = params.get('q') ?? '';
  if (kindSelect) kindSelect.value = optionValue(kindSelect, params.get('kind') ?? 'all');
  if (implementedSelect) {
    implementedSelect.value = optionValue(
      implementedSelect,
      params.get('implemented') ?? 'all'
    );
  }
  if (supportSelect) {
    supportSelect.value = optionValue(supportSelect, params.get('support') ?? 'all');
  }
}

function syncParams(query, kind, implemented, support) {
  const url = new URL(window.location.href);
  const values = { q: query, kind, implemented, support };
  for (const [key, value] of Object.entries(values)) {
    if (!value || value === 'all') {
      url.searchParams.delete(key);
    } else {
      url.searchParams.set(key, value);
    }
  }
  window.history.replaceState(null, '', url);
}

function update() {
  if (!form || !input || !status || !empty || !list) {
    return;
  }

  const query = input.value.trim().toLowerCase();
  const kind = kindSelect?.value ?? 'all';
  const implemented = implementedSelect?.value ?? 'all';
  const support = supportSelect?.value ?? 'all';
  const filtered = query || kind !== 'all' || implemented !== 'all' || support !== 'all';
  if (resetButton) resetButton.hidden = !filtered;
  syncParams(input.value.trim(), kind, implemented, support);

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
  form.addEventListener('reset', () => {
    window.setTimeout(update, 0);
  });

  readParams();
  try {
    records = await loadRecords();
    update();
  } catch (error) {
    status.textContent = 'Could not load search data.';
    console.error(error);
  }
}
