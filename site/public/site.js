// Open the sidebar on wide screens and close it on narrow screens.
// The <details> element starts closed, so the main content is not pushed
// down on phones.
const sidebar = document.querySelector('.sidebar-details');
const wide = window.matchMedia('(min-width: 52.0625rem)');

if (sidebar) {
  sidebar.open = wide.matches;
  wide.addEventListener('change', (event) => {
    sidebar.open = event.matches;
  });
}
