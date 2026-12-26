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
    <link rel="stylesheet" href="/assets/xterm.css" />
    <script src="/assets/xterm.js"></script>
    <script src="/assets/addon-fit.js"></script>

    <style>
        :root {
            --bg-dark: #1a1a1a;
            --sidebar-bg: #252526;
            --accent: #007acc;
            --text: #cccccc;
            --active-green: #00ff00;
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
            border-right: 1px solid #333;
            display: flex;
            flex-direction: column;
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
            align-items: center;
            justify-content: center;
            height: 100%;
            color: #555;
            font-style: italic;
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
            <div class="placeholder">Select an Agent</div>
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
                        placeholder.textContent = 'Sessió tancada. Selecciona un altre agent.';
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
    <title>Hub Login</title>
    <meta name="viewport" content="width=device-width, initial-scale=1">
    <style>
        body { background: #121212; color: #e0e0e0; font-family: 'Segoe UI', sans-serif; display: flex; justify-content: center; align-items: center; height: 100vh; margin: 0; }
        .login-card { background: #1e1e1e; padding: 2rem; border-radius: 12px; box-shadow: 0 10px 30px rgba(0,0,0,0.5); width: 100%; max-width: 350px; }
        h2 { text-align: center; color: #00ff41; margin-bottom: 1.5rem; font-family: monospace; }
        input { width: 100%; padding: 12px; margin: 10px 0; border-radius: 6px; border: 1px solid #333; background: #252525; color: white; box-sizing: border-box; }
        button { width: 100%; padding: 12px; background: #007bff; border: none; color: white; border-radius: 6px; cursor: pointer; font-weight: bold; margin-top: 10px; }
        button:hover { background: #0056b3; }
        .error { color: #ff4444; font-size: 0.8rem; text-align: center; display: none; }
    </style>
</head>
<body>
    <div class="login-card">
        <h2>HUB_AUTH</h2>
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
        "<!DOCTYPE html><html><head><meta charset='UTF-8'><title>2FA Configuration</title></head>\
        <body style='background:#1a1a1a;color:white;text-align:center;padding:50px;font-family:sans-serif;'>\
            <h2>2FA Configuration</h2>\
            <p>Scan Code with Google Authenticator, Microsoft Authenticator, Authy ...:</p>\
            <img src='data:image/png;base64,{}' style='border:10px solid white; border-radius:10px;' />\
            <p style='margin-top:20px;'>Manual Key: <code>{}</code></p>\
            <br><a href='/' style='color:#007bff;'>Back to Dashboard</a>\
        </body></html>",
        safe_qr, safe_secret
    )
}
