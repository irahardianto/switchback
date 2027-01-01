(function () {
  try {
    var stored = localStorage.getItem('switchback-theme');
    var theme = stored === 'dark' || stored === 'light' || stored === 'system' ? stored : 'light';
    var root = document.documentElement;
    root.classList.remove('light', 'dark');
    if (theme === 'dark' || theme === 'light') {
      root.classList.add(theme);
    }
  } catch {
    document.documentElement.classList.add('light');
  }
})();
