try {
  var p = JSON.parse(localStorage.getItem('xmedia.preferences') || '{}')
  var m = p.theme_mode || 'system'
  var d = m === 'dark' || (m !== 'light' && matchMedia('(prefers-color-scheme: dark)').matches)
  var root = document.documentElement
  root.classList.toggle('dark', Boolean(d))
  root.dataset.theme = d ? 'dark' : 'light'

  var mt = document.querySelector('meta[name="theme-color"]')
  if (mt) {
    mt.content = d ? '#09090b' : '#ffffff'
  }

  var icon = typeof p.app_icon === 'string' ? p.app_icon.trim().toLowerCase() : ''
  if (icon === 'porcelain' || icon === 'obsidian' || icon === 'monolith' || icon === 'cobalt') {
    var fav = document.getElementById('app-favicon')
    if (fav) {
      fav.setAttribute('href', '/icons/' + icon + '.svg')
    }
  }

  var sa = JSON.parse(sessionStorage.getItem('xmedia.host_safe_area') || 'null')
  if (sa && typeof sa === 'object') {
    var st = root.style
    if (typeof sa.top === 'number' && sa.top >= 0) st.setProperty('--host-safe-area-top', sa.top + 'px')
    if (typeof sa.right === 'number' && sa.right >= 0) st.setProperty('--host-safe-area-right', sa.right + 'px')
    if (typeof sa.bottom === 'number' && sa.bottom >= 0) st.setProperty('--host-safe-area-bottom', sa.bottom + 'px')
    if (typeof sa.left === 'number' && sa.left >= 0) st.setProperty('--host-safe-area-left', sa.left + 'px')
  }
} catch (e) {
  // ignore storage/media errors
}
