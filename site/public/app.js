const input = document.querySelector('#property-search');
const status = document.querySelector('#search-status');
const empty = document.querySelector('#search-empty');
const items = Array.from(document.querySelectorAll('[data-property]'));

function update() {
  const query = input.value.trim().toLowerCase();
  let matches = 0;

  for (const item of items) {
    const name = item.dataset.property ?? '';
    const visible = name.includes(query);
    item.hidden = !visible;
    if (visible) matches += 1;
  }

  status.textContent = query
    ? `${matches} of ${items.length} properties match "${input.value.trim()}".`
    : '';
  empty.hidden = matches !== 0;
}

if (input && status && empty) {
  input.addEventListener('input', update);
  update();
}
