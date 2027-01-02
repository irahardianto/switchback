(function () {
  try {
    const stored = localStorage.getItem('switchback-theme');
    const theme = stored === 'dark' || stored === 'light' || stored === 'system' ? stored : 'light';
    const root = document.documentElement;
    root.classList.remove('light', 'dark');
    if (theme === 'dark' || theme === 'light') {
      root.classList.add(theme);
    }
  } catch {
    document.documentElement.classList.add('light');
  }
})();
