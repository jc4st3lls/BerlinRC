//! HTML content helpers for the berlinweb UI.
//!
//! Exports static pages (`INDEX_PAGE`, `LOGIN_PAGE`) and the `setup_2fa` helper.
//! All frontend terminal assets (`@xterm/xterm` and `@xterm/addon-fit`) are
//! served locally from `/assets/*` and all dynamic values are inserted via safe
//! DOM APIs (`textContent`) to prevent XSS.

/// HTML page for the main dashboard with terminal interface and agent list.
pub const INDEX_PAGE: &str = r#"<!DOCTYPE html>
<html lang="es">
<head>
    <meta charset="UTF-8">
    <title>BerlinRC Agent Hub</title>
    <link rel="icon" type="image/png" href="/assets/logo.png" />
    <link rel="stylesheet" href="/assets/xterm.css" />
    <script src="/assets/xterm.js"></script>
    <script src="/assets/addon-fit.js"></script>

    <style>
        :root {
            --bg-dark: #0d1117;
            --sidebar-bg: #161b22;
            --accent: #00d4ff;
            --text: #c9d1d9;
            --active-green: #00ff88;
        }

        body {
            display: flex;
            height: 100vh;
            margin: 0;
            background: var(--bg-dark);
            color: var(--text);
            font-family: 'Segoe UI', Tahoma, Geneva, Verdana, sans-serif;
        }

        #sidebar {
            width: 280px;
            background: var(--sidebar-bg);
            border-right: 1px solid #30363d;
            display: flex;
            flex-direction: column;
        }

        .sidebar-brand {
            padding: 16px 15px;
            border-bottom: 1px solid #30363d;
            display: flex;
            align-items: center;
            gap: 12px;
            background: #0d1117;
        }

        .brand-logo {
            width: 40px;
            height: 40px;
            border-radius: 8px;
            object-fit: cover;
            border: 1px solid #30363d;
        }

        .brand-title {
            font-size: 18px;
            font-weight: 700;
            letter-spacing: 0.4px;
            color: #ffffff;
        }

        .brand-title span {
            color: var(--accent);
        }

        .brand-subtitle {
            font-size: 11px;
            color: #8b949e;
            letter-spacing: 0.6px;
            text-transform: uppercase;
        }

        .sidebar-header {
            padding: 15px;
            font-size: 14px;
            font-weight: bold;
            text-transform: uppercase;
            border-bottom: 1px solid #333;
            display: flex;
            justify-content: space-between;
            align-items: center;
            gap: 8px;
        }

        .sidebar-actions {
            display: flex;
            gap: 8px;
            align-items: center;
        }

        .icon-btn {
            background: none;
            border: 1px solid #444;
            border-radius: 4px;
            color: var(--text);
            cursor: pointer;
            padding: 3px 7px;
            font-size: 12px;
        }

        .icon-btn:hover {
            border-color: var(--accent);
            color: #fff;
        }

        #agent-list {
            flex-grow: 1;
            overflow-y: auto;
        }

        .agent-item {
            display: flex;
            align-items: center;
            justify-content: space-between;
            padding: 12px 15px;
            cursor: pointer;
            transition: background 0.2s;
            border-bottom: 1px solid #2d2d2d;
        }

        .agent-item:hover {
            background: #37373d;
        }

        .agent-item.active {
            background: #37373d;
            border-left: 3px solid var(--accent);
        }

        .agent-info {
            display: flex;
            align-items: center;
            font-family: 'Cascadia Code', monospace;
            font-size: 12px;
        }

        .status-dot {
            width: 8px;
            height: 8px;
            background-color: #444;
            border-radius: 50%;
            margin-right: 10px;
            transition: all 0.3s;
        }

        .status-dot.unread {
            background-color: var(--active-green);
            box-shadow: 0 0 8px var(--active-green);
        }

        .close-btn {
            color: #666;
            font-size: 18px;
            padding: 0 5px;
            line-height: 1;
            background: none;
            border: none;
            cursor: pointer;
        }

        .close-btn:hover {
            color: #ff4444;
        }

        #terminal-container {
            flex-grow: 1;
            padding: 10px;
            background: var(--bg-dark);
            position: relative;
            display: flex;
            flex-direction: column;
        }

        #terminal {
            width: 100%;
            flex-grow: 1;
        }

        .placeholder {
            display: flex;
            flex-direction: column;
            align-items: center;
            justify-content: center;
            gap: 14px;
            height: 100%;
            color: #8b949e;
            font-style: italic;
        }

        .placeholder img {
            width: 120px;
            height: 120px;
            border-radius: 16px;
            opacity: 0.45;
        }

        #agent-info-banner {
            background: #2d2d2d;
            color: #eee;
            padding: 10px 20px;
            display: none;
            gap: 25px;
            font-family: 'Cascadia Code', monospace;
            font-size: 13px;
            border-bottom: 1px solid #444;
            align-items: center;
        }

        .info-label {
            color: var(--accent);
            font-weight: bold;
            margin-right: 5px;
        }

        .info-value {
            color: #ffffff;
        }
    </style>
</head>
<body>

    <div id="sidebar">
        <div class="sidebar-brand">
            <img src="/assets/logo.png" alt="BerlinRC" class="brand-logo" />
            <div>
                <div class="brand-title">Berlin<span>RC</span></div>
                <div class="brand-subtitle">C2C Terminal Hub</div>
            </div>
        </div>
        <div class="sidebar-header">
            <span>Online Agents</span>
            <div class="sidebar-actions">
                <button id="refresh-btn" class="icon-btn" title="Refresh agents">🔄</button>
                <button id="logout-btn" class="icon-btn" title="Sign out">Logout</button>
            </div>
        </div>
        <div id="agent-list"></div>
    </div>

    <div id="terminal-container">
        <div id="agent-info-banner"></div>
        <div id="terminal">
            <div class="placeholder">
                <img src="/assets/logo.png" alt="BerlinRC" />
                <span>Select an Agent</span>
            </div>
        </div>
    </div>

    <script>
        const sessions = {};
        let currentActiveId = null;
        let csrfToken = '';

        async function loadCsrfToken() {
            try {
                const res = await fetch('/api/csrf');
                if (res.status === 401) {
                    window.location.href = '/login';
                    return;
                }
                if (res.ok) {
                    const data = await res.json();
                    csrfToken = data.csrf_token || '';
                }
            } catch (e) {
                console.error("Error loading CSRF token:", e);
            }
        }

        async function logout() {
            try {
                await fetch('/logout', {
                    method: 'POST',
                    headers: { 'X-CSRF-Token': csrfToken }
                });
            } finally {
                window.location.href = '/login';
            }
        }

        async function refreshAgents() {
            try {
                const res = await fetch('/api/agents');
                if (res.status === 401) {
                    window.location.href = '/login';
                    return;
                }
                const ids = await res.json();
                renderAgentList(ids);
            } catch (e) {
                console.error("Error loading agents:", e);
            }
        }

        function renderAgentList(ids) {
            const list = document.getElementById('agent-list');
            const fragment = document.createDocumentFragment();

            for (const id of ids) {
                const item = document.createElement('div');
                item.className = 'agent-item' + (id === currentActiveId ? ' active' : '');
                item.dataset.id = id;
                item.addEventListener('click', () => handleAgentClick(id));

                const info = document.createElement('div');
                info.className = 'agent-info';

                const dot = document.createElement('div');
                dot.className = 'status-dot' + ((sessions[id] && sessions[id].unread) ? ' unread' : '');

                const label = document.createElement('span');
                label.textContent = id;

                info.appendChild(dot);
                info.appendChild(label);

                const closeBtn = document.createElement('button');
                closeBtn.className = 'close-btn';
                closeBtn.type = 'button';
                closeBtn.textContent = '×';
                closeBtn.addEventListener('click', (event) => closeSession(event, id));

                item.appendChild(info);
                item.appendChild(closeBtn);
                fragment.appendChild(item);
            }

            list.replaceChildren(fragment);
        }

        function handleAgentClick(id) {
            if (!sessions[id]) {
                createNewSession(id);
            } else {
                switchToTerminal(id);
            }
        }

        function createNewSession(id) {
            const term = new Terminal({
                cursorBlink: true,
                fontFamily: 'monospace',
                theme: {
                    background: '#1a1b26',
                    foreground: '#cfc9c2',
                    cursor: '#ff9e64'
                },
                rows: 35,
                cols: 132,
            });
            const fitAddon = new FitAddon.FitAddon();
            term.loadAddon(fitAddon);

            const protocol = window.location.protocol === 'https:' ? 'wss:' : 'ws:';
            const socket = new WebSocket(`${protocol}//${window.location.host}/ws/${encodeURIComponent(id)}`);
            socket.binaryType = 'arraybuffer';

            socket.onmessage = (event) => {
                const data = new Uint8Array(event.data);
                term.write(data);

                if (currentActiveId !== id) {
                    sessions[id].unread = true;
                    updateAgentUI(id);
                }
            };

            term.onData(data => {
                if (socket.readyState === WebSocket.OPEN) {
                    socket.send(data);
                }
            });

            socket.onclose = () => {
                term.writeln('\r\n\x1b[31m[Agent desconectat]\x1b[0m');
            };

            sessions[id] = { term, socket, unread: false };
            switchToTerminal(id);
        }

        function makeInfoField(labelText, valueText) {
            const wrapper = document.createElement('div');
            const label = document.createElement('span');
            label.className = 'info-label';
            label.textContent = labelText;

            const value = document.createElement('span');
            value.className = 'info-value';
            value.textContent = valueText;

            wrapper.appendChild(label);
            wrapper.appendChild(value);
            return wrapper;
        }

        async function switchToTerminal(id) {
            currentActiveId = id;
            const banner = document.getElementById('agent-info-banner');

            try {
                const response = await fetch(`/api/agent/${encodeURIComponent(id)}`);
                if (response.ok) {
                    const data = await response.json();
                    const osLower = String(data.os || '').toLowerCase();
                    let icon = '💻';
                    if (osLower.includes('win')) icon = '🪟';
                    if (osLower.includes('linux')) icon = '🐧';

                    banner.style.display = 'flex';
                    banner.replaceChildren(
                        makeInfoField(`${icon} OS:`, String(data.os || '')),
                        makeInfoField('ARCH:', String(data.arch || '')),
                        makeInfoField('HOSTNAME:', String(data.hostname || ''))
                    );
                } else {
                    banner.style.display = 'none';
                }
            } catch (err) {
                console.error("Error obtenint info de l'agent:", err);
                banner.style.display = 'none';
            }

            const container = document.getElementById('terminal');
            container.replaceChildren();
            sessions[id].unread = false;
            sessions[id].term.open(container);
            sessions[id].term.focus();

            document.querySelectorAll('.agent-item').forEach(el => {
                el.classList.toggle('active', el.dataset.id === id);
            });
            updateAgentUI(id);
        }

        async function closeSession(event, id) {
            event.stopPropagation();
            if (!confirm(`Vols tancar la sessió de l'agent ${id}?`)) return;

            try {
                const res = await fetch(`/api/agent/${encodeURIComponent(id)}`, {
                    method: 'DELETE',
                    headers: { 'X-CSRF-Token': csrfToken }
                });

                if (res.ok) {
                    if (sessions[id]) {
                        sessions[id].socket.close();
                        sessions[id].term.dispose();
                        delete sessions[id];
                    }

                    if (currentActiveId === id) {
                        const container = document.getElementById('terminal');
                        const placeholder = document.createElement('div');
                        placeholder.className = 'placeholder';
                        const img = document.createElement('img');
                        img.src = '/assets/logo.png';
                        img.alt = 'BerlinRC';
                        const text = document.createElement('span');
                        text.textContent = 'Sessió tancada. Selecciona un altre agent.';
                        placeholder.appendChild(img);
                        placeholder.appendChild(text);
                        container.replaceChildren(placeholder);
                        document.getElementById('agent-info-banner').style.display = 'none';
                        currentActiveId = null;
                    }
                    refreshAgents();
                }
            } catch (e) {
                console.error("Error tancant agent:", e);
            }
        }

        function updateAgentUI(id) {
            document.querySelectorAll('.agent-item').forEach(el => {
                if (el.dataset.id === id) {
                    const dot = el.querySelector('.status-dot');
                    if (dot) {
                        dot.classList.toggle('unread', Boolean(sessions[id] && sessions[id].unread));
                    }
                }
            });
        }

        document.getElementById('refresh-btn').addEventListener('click', refreshAgents);
        document.getElementById('logout-btn').addEventListener('click', logout);

        loadCsrfToken().then(() => {
            refreshAgents();
            setInterval(refreshAgents, 5000);
        });
    </script>
</body>
</html>"#;

/// HTML page for authentication with password and OTP input.
pub const LOGIN_PAGE: &str = r#"<!DOCTYPE html>
<html>
<head>
    <meta charset="UTF-8">
    <title>BerlinRC — Login</title>
    <link rel="icon" type="image/png" href="/assets/logo.png" />
    <meta name="viewport" content="width=device-width, initial-scale=1">
    <style>
        body { background: #0d1117; color: #e6edf3; font-family: 'Segoe UI', sans-serif; display: flex; justify-content: center; align-items: center; height: 100vh; margin: 0; }
        .login-card { background: #161b22; border: 1px solid #30363d; padding: 2.2rem 2rem; border-radius: 14px; box-shadow: 0 14px 40px rgba(0,0,0,0.55); width: 100%; max-width: 360px; }
        .login-logo { display: block; width: 132px; height: 132px; margin: 0 auto 1.2rem; border-radius: 16px; object-fit: cover; }
        .login-subtitle { text-align: center; color: #8b949e; font-size: 0.85rem; margin: -0.4rem 0 1.4rem; letter-spacing: 0.5px; text-transform: uppercase; }
        input { width: 100%; padding: 12px; margin: 8px 0; border-radius: 6px; border: 1px solid #30363d; background: #0d1117; color: #e6edf3; box-sizing: border-box; font-size: 0.95rem; }
        input:focus { outline: none; border-color: #00d4ff; }
        button { width: 100%; padding: 12px; background: #00a8cc; border: none; color: #0d1117; border-radius: 6px; cursor: pointer; font-weight: 700; margin-top: 12px; font-size: 0.95rem; transition: background 0.15s; }
        button:hover { background: #00d4ff; }
        .error { color: #ff6b6b; font-size: 0.82rem; text-align: center; display: none; margin-top: 12px; }
    </style>
</head>
<body>
    <div class="login-card">
        <img src="/assets/logo.png" alt="BerlinRC" class="login-logo" />
        <div class="login-subtitle">Secure C2C Hub Authentication</div>
        <form action="/login" method="POST">
            <input type="password" name="password" placeholder="Password" autocomplete="current-password" required>
            <input type="text" name="otp_code" placeholder="000000 (OTP)" inputmode="numeric" pattern="[0-9]{6}" autocomplete="one-time-code" required>
            <button type="submit">Sign In</button>
        </form>
        <div id="msg" class="error">Bad credentials</div>
    </div>
    <script>
        if (window.location.search.includes('error')) {
            document.getElementById('msg').style.display = 'block';
        }
    </script>
</body>
</html>"#;

fn escape_html(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#x27;")
}

/// Generate 2FA setup page with QR code and secret key.
pub async fn setup_2fa(qr_png_b64: &str, otp_secret: &str) -> String {
    let safe_qr = escape_html(qr_png_b64);
    let safe_secret = escape_html(otp_secret);
    format!(
        "<!DOCTYPE html><html><head><meta charset='UTF-8'><title>BerlinRC — 2FA Configuration</title>\
        <link rel='icon' type='image/png' href='/assets/logo.png' /></head>\
        <body style='background:#0d1117;color:#e6edf3;text-align:center;padding:50px;font-family:sans-serif;'>\
            <img src='/assets/logo.png' alt='BerlinRC' style='width:96px;height:96px;border-radius:14px;margin-bottom:12px;' />\
            <h2>2FA Configuration</h2>\
            <p>Scan Code with Google Authenticator, Microsoft Authenticator, Authy ...:</p>\
            <img src='data:image/png;base64,{}' style='border:10px solid white; border-radius:10px;' />\
            <p style='margin-top:20px;'>Manual Key: <code>{}</code></p>\
            <br><a href='/' style='color:#00d4ff;'>Back to Dashboard</a>\
        </body></html>",
        safe_qr, safe_secret
    )
}
