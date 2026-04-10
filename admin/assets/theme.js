(function() {
    const editorEl = document.getElementById('code-editor');
    const saveBtn = document.getElementById('save-theme-settings');
    const cancelLink = document.getElementById('theme-cancel-link');
    const navDropdown = document.getElementById('theme-nav-dropdown');
    const previewIframe = document.getElementById('theme-preview-iframe');
    const fileTreeEl = document.getElementById('theme-file-tree');
    const backLink = document.querySelector('a[href="/ghost/settings"]:not(#theme-cancel-link)');
    
    let editor;
    let currentPath = null;
    let dirty = false;
    let activeTab = 'brand';
    let firstPostUrl = null;

    // Initialize CodeMirror
    if (editorEl) {
        editor = CodeMirror(editorEl, {
            lineNumbers: true,
            theme: 'monokai',
            mode: 'handlebars',
            value: '',
            extraKeys: {
                "Cmd-S": function(instance) { if (!saveBtn.disabled) saveBtn.click(); },
                "Ctrl-S": function(instance) { if (!saveBtn.disabled) saveBtn.click(); }
            }
        });
        
        editor.on('change', () => {
            setDirty(true);
        });
    }

    function setDirty(isDirty) {
        dirty = isDirty;
        if (dirty) {
            saveBtn.disabled = false;
            saveBtn.classList.remove('opacity-40', 'bg-grey-200', 'text-black', 'dark:bg-grey-900', 'dark:text-white', 'cursor-default');
            saveBtn.classList.add('bg-black', 'text-white', 'dark:bg-white', 'dark:text-black', 'cursor-pointer');
        } else {
            saveBtn.disabled = true;
            saveBtn.classList.add('opacity-40', 'bg-grey-200', 'text-black', 'dark:bg-grey-900', 'dark:text-white', 'cursor-default');
            saveBtn.classList.remove('bg-black', 'text-white', 'dark:bg-white', 'dark:text-black', 'cursor-pointer');
        }
    }

    function navigateAway() {
        dirty = false;
        window.onbeforeunload = null;
        window.location.href = '/ghost/settings';
    }

    function handleLeave(e) {
        if (dirty) {
            e.preventDefault();
            e.stopPropagation();

            if (window.showUnsavedChangesModal) {
                window.showUnsavedChangesModal(navigateAway);
            } else if (confirm('You have unsaved changes. Are you sure you want to leave?')) {
                navigateAway();
            }
            return false;
        }
    }

    if (cancelLink) {
        cancelLink.addEventListener('click', handleLeave);
    }

    if (backLink) {
        // Store the href and remove HTMX attributes so HTMX doesn't intercept
        // the click before our handler can show the unsaved changes modal
        backLink.setAttribute('data-href', backLink.getAttribute('href'));
        backLink.removeAttribute('hx-get');
        backLink.removeAttribute('hx-target');
        backLink.removeAttribute('hx-push-url');
        backLink.addEventListener('click', handleLeave);
    }

    window.onbeforeunload = function() {
        if (dirty) return 'You have unsaved changes. Are you sure you want to leave?';
    };

    function snakeToTitleCase(str) {
        return str.split('_').map(word => word.charAt(0).toUpperCase() + word.slice(1)).join(' ');
    }

    // Dropdown Navigation
    navDropdown.onchange = (e) => {
        const nextTab = e.target.value;
        const previousTab = activeTab;

        if (dirty) {
            navDropdown.value = previousTab;
            if (window.showUnsavedChangesModal) {
                window.showUnsavedChangesModal(() => {
                    setDirty(false);
                    navDropdown.value = nextTab;
                    switchTab(nextTab);
                });
            } else if (confirm('You have unsaved changes. Discard?')) {
                setDirty(false);
                navDropdown.value = nextTab;
                switchTab(nextTab);
            }
            return;
        }

        switchTab(nextTab);
    };

    // HTMX Navigation Protection
    document.addEventListener('htmx:confirm', function(evt) {
        // If we are navigating away from the theme editor and have unsaved changes
        if (dirty && evt.detail.elt.closest('a[href="/ghost/settings"]')) {
            evt.preventDefault();
            if (window.showUnsavedChangesModal) {
                window.showUnsavedChangesModal(() => {
                    setDirty(false);
                    evt.detail.issueRequest();
                });
            } else if (confirm('You have unsaved changes. Discard?')) {
                setDirty(false);
                evt.detail.issueRequest();
            }
        }
    });

    async function switchTab(tab) {
        activeTab = tab;
        
        ['brand', 'site', 'homepage', 'post', 'announcement', 'files', 'installed'].forEach(t => {
            const el = document.getElementById(`tab-${t}`);
            if (el) el.classList.add('hidden');
        });
        
        const targetTab = document.getElementById(`tab-${tab}`);
        if (targetTab) targetTab.classList.remove('hidden');

        // Toggle Editor vs Preview
        if (tab === 'files') {
            document.getElementById('theme-preview-container').classList.add('hidden');
            document.getElementById('theme-editor-container').classList.remove('hidden');
            loadFiles();
        } else if (tab === 'installed') {
            document.getElementById('theme-preview-container').classList.remove('hidden');
            document.getElementById('theme-editor-container').classList.add('hidden');
            loadThemes();
        } else {
            document.getElementById('theme-preview-container').classList.remove('hidden');
            document.getElementById('theme-editor-container').classList.add('hidden');
            if (['site', 'homepage', 'post'].includes(tab)) {
                loadCustomSettings();
            }

            // Preview Context Logic
            if (tab === 'post' && !firstPostUrl) {
                try {
                    const resp = await fetch('/ghost/api/admin/posts?limit=1');
                    const data = await resp.json();
                    if (data.posts && data.posts.length > 0) {
                        const post = data.posts[0];
                        firstPostUrl = `/${post.slug}`;
                    }
                } catch (e) {
                    console.error('Error fetching first post:', e);
                }
            }
            
            // Clear srcdoc and update to the new context immediately
            previewIframe.srcdoc = '';
            await updatePreview();
        }
    }

    // Load Files
    async function loadFiles() {
        try {
            const resp = await fetch('/ghost/api/admin/themes/structure');
            const data = await resp.json();
            renderFileTree(data, fileTreeEl);
        } catch (e) {
            fileTreeEl.innerHTML = `<p class="text-red-500">Error loading files: ${e.message}</p>`;
        }
    }

    function renderFileTree(items, container, level = 0) {
        if (level === 0) container.innerHTML = '';
        
        items.forEach(item => {
            const div = document.createElement('div');
            div.className = item.is_dir ? 'folder-item' : 'file-item';
            div.style.paddingLeft = `${level * 10 + 8}px`;
            
            if (item.is_dir) {
                div.innerHTML = `<span>▸ 📁 ${item.name}</span>`;
                container.appendChild(div);
                
                const childrenContainer = document.createElement('div');
                childrenContainer.className = 'folder-children hidden';
                container.appendChild(childrenContainer);
                
                div.onclick = (e) => {
                    e.stopPropagation();
                    const isHidden = childrenContainer.classList.toggle('hidden');
                    div.querySelector('span').innerText = `${isHidden ? '▸' : '▾'} ${isHidden ? '📁' : '📂'} ${item.name}`;
                };
                
                if (item.children) {
                    renderFileTree(item.children, childrenContainer, level + 1);
                }
            } else {
                div.innerHTML = `<span>📄 ${item.name}</span>`;
                div.onclick = (e) => {
                    e.stopPropagation();
                    loadFile(item.path);
                };
                if (currentPath === item.path) div.classList.add('active');
                container.appendChild(div);
            }
        });
    }

    async function loadFile(path) {
        if (dirty) {
            if (window.showUnsavedChangesModal) {
                window.showUnsavedChangesModal(() => {
                    setDirty(false);
                    loadFile(path);
                });
                return;
            } else if (confirm('You have unsaved changes. Discard?')) {
                setDirty(false);
                loadFile(path);
                return;
            }
            return;
        }
        
        try {
            currentPath = path;
            const resp = await fetch(`/ghost/api/admin/themes/files/${path}`);
            const data = await resp.json();
            
            editor.setValue(data.content);
            
            // Set mode based on extension
            const ext = path.split('.').pop();
            const modes = {
                'js': 'javascript',
                'css': 'css',
                'json': 'javascript',
                'hbs': 'handlebars',
                'html': 'htmlmixed'
            };
            editor.setOption('mode', modes[ext] || 'handlebars');
            
            setDirty(false);
            
            // Highlight active in tree
            document.querySelectorAll('.file-item').forEach(el => {
                if (el.innerText.includes(path.split('/').pop())) el.classList.add('active');
                else el.classList.remove('active');
            });
        } catch (e) {
            alert('Error loading file: ' + e.message);
        }
    }

    // Load Themes
    async function loadThemes() {
        const themeListEl = document.getElementById('installed-themes-list');
        try {
            const resp = await fetch('/ghost/api/admin/themes');
            const data = await resp.json();
            renderThemes(data.themes, themeListEl);
        } catch (e) {
            themeListEl.innerHTML = `<p class="text-red-500">Error loading themes: ${e.message}</p>`;
        }
    }

    function renderThemes(themes, container) {
        container.innerHTML = '';
        
        // Sort themes: Source (default) first, then active, then alphabetical
        themes.sort((a, b) => {
            if (a.name.toLowerCase() === 'source') return -1;
            if (b.name.toLowerCase() === 'source') return 1;
            if (a.active) return -1;
            if (b.active) return 1;
            return a.name.localeCompare(b.name);
        });

        themes.forEach(theme => {
            const row = document.createElement('div');
            row.className = 'flex items-center justify-between p-3 rounded bg-grey-100 dark:bg-grey-950/50 border border-transparent dark:border-grey-900 mb-2';
            
            const nameCol = document.createElement('div');
            nameCol.className = 'flex flex-col px-3 py-2';
            
            let displayName = theme.name;
            if (theme.name.toLowerCase() === 'source') {
                displayName += ' ( Default)';
            }
            
            const nameSpan = document.createElement('span');
            nameSpan.className = 'text-sm font-semibold text-black transition-colors';
            nameSpan.innerText = displayName;
            nameCol.appendChild(nameSpan);
            
            if (theme.active) {
                const activeLabel = document.createElement('span');
                activeLabel.className = 'text-[10px] font-bold uppercase text-green-500 mt-0.5';
                activeLabel.innerText = 'Active';
                nameCol.appendChild(activeLabel);
            } else {
                const activateBtn = document.createElement('button');
                activateBtn.className = 'text-[10px] font-bold uppercase text-blue-600 dark:text-blue-400 hover:underline cursor-pointer text-left px-0 bg-transparent border-none mt-0.5 transition-colors';
                activateBtn.innerText = 'Activate';
                activateBtn.onclick = () => {
                    window.showConfirmModal({
                        title: 'Activate theme',
                        message: `Are you sure you want to activate the theme "${theme.name}"?`,
                        okText: 'Activate',
                        danger: false,
                        onConfirm: () => activateTheme(theme.name)
                    });
                };
                nameCol.appendChild(activateBtn);
            }
            
            row.appendChild(nameCol);
            
            const actions = document.createElement('div');
            actions.className = 'flex items-center gap-1 px-3';
            
            const downloadBtn = document.createElement('button');
            downloadBtn.className = 'p-1.5 rounded hover:bg-grey-200 dark:hover:bg-grey-800 cursor-pointer bg-transparent border-none text-grey-700 dark:text-grey-400 transition-all';
            downloadBtn.title = 'Download theme';
            downloadBtn.innerHTML = `
                <svg viewBox="0 0 24 24" style="width: 16px; height: 16px;" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                    <path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"></path>
                    <polyline points="7 10 12 15 17 10"></polyline>
                    <line x1="12" y1="15" x2="12" y2="3"></line>
                </svg>
            `;
            downloadBtn.onclick = () => downloadTheme(theme.name);
            actions.appendChild(downloadBtn);
            
            const deleteBtn = document.createElement('button');
            deleteBtn.className = 'p-1.5 rounded hover:bg-red-100 dark:hover:bg-red-900/30 cursor-pointer bg-transparent border-none text-red-600 dark:text-red-500 disabled:opacity-20 disabled:cursor-default transition-all';
            deleteBtn.title = 'Delete theme';
            deleteBtn.innerHTML = `
                <svg viewBox="0 0 24 24" style="width: 16px; height: 16px;" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                    <polyline points="3 6 5 6 21 6"></polyline>
                    <path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6m3 0V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"></path>
                    <line x1="10" y1="11" x2="10" y2="17"></line>
                    <line x1="14" y1="11" x2="14" y2="17"></line>
                </svg>
            `;
            
            // Can't delete the active theme or the default theme "Source"
            if (theme.active || theme.name.toLowerCase() === 'source') {
                deleteBtn.disabled = true;
            } else {
                deleteBtn.onclick = () => {
                    window.showConfirmModal({
                        title: 'Delete theme',
                        message: `Are you sure you want to delete the theme "${theme.name}"? This cannot be undone.`,
                        okText: 'Delete',
                        danger: true,
                        onConfirm: () => deleteTheme(theme.name)
                    });
                };
            }
            actions.appendChild(deleteBtn);
            
            row.appendChild(actions);
            container.appendChild(row);
        });
    }

    async function activateTheme(name) {
        try {
            const resp = await fetch(`/ghost/api/admin/themes/${name}/activate`, {
                method: 'PUT'
            });
            if (resp.ok) {
                loadThemes();
                // Important: reload the preview after activation
                refreshPreview();
            } else {
                const err = await resp.json();
                alert('Error activating theme: ' + (err.errors?.[0]?.message || resp.statusText));
            }
        } catch (e) {
            alert('Error activating theme: ' + e.message);
        }
    }

    function downloadTheme(name) {
        window.location.href = `/ghost/api/admin/themes/${name}/download`;
    }

    async function deleteTheme(name) {
        try {
            const resp = await fetch(`/ghost/api/admin/themes/${name}`, {
                method: 'DELETE'
            });
            if (resp.ok) {
                loadThemes();
            } else {
                const err = await resp.json();
                alert('Error deleting theme: ' + (err.errors?.[0]?.message || resp.statusText));
            }
        } catch (e) {
            alert('Error deleting theme: ' + e.message);
        }
    }

    // Upload Theme
    const uploadBtn = document.getElementById('upload-theme-btn');
    const uploadInput = document.getElementById('theme-upload-input');

    if (uploadBtn) {
        uploadBtn.onclick = () => uploadInput.click();
        uploadInput.onchange = async (e) => {
            const file = e.target.files[0];
            if (!file) return;

            const formData = new FormData();
            formData.append('file', file);

            try {
                uploadBtn.innerText = 'Uploading...';
                uploadBtn.disabled = true;
                
                const resp = await fetch('/ghost/api/admin/themes/upload', {
                    method: 'POST',
                    body: formData
                });
                
                if (resp.ok) {
                    loadThemes();
                } else {
                    const err = await resp.json();
                    alert('Error uploading theme: ' + (err.errors?.[0]?.message || resp.statusText));
                }
            } catch (e) {
                alert('Error uploading theme: ' + e.message);
            } finally {
                uploadBtn.innerText = 'Upload theme';
                uploadBtn.disabled = false;
                uploadInput.value = '';
            }
        };
    }

    // Load Custom Settings
    async function loadCustomSettings() {
        try {
            const resp = await fetch('/ghost/api/admin/custom_theme_settings');
            const data = await resp.json();
            renderCustomSettings(data.custom_theme_settings);
        } catch (e) {
            console.error('Error loading custom settings:', e);
        }
    }

    function renderCustomSettings(settings) {
        const groups = {
            'site': document.getElementById('custom-settings-site'),
            'homepage': document.getElementById('custom-settings-homepage'),
            'post': document.getElementById('custom-settings-post')
        };

        // Clear all
        Object.values(groups).forEach(el => el.innerHTML = '');

        settings.forEach(s => {
            const groupKey = (s.group || 'site').toLowerCase();
            const container = groups[groupKey] || groups['site'];
            
            const div = document.createElement('div');
            div.className = 'brand-setting';
            if (s.type === 'boolean') div.className = 'setting-row-boolean';
            
            const label = document.createElement('label');
            label.innerText = snakeToTitleCase(s.key);
            div.appendChild(label);

            let input;
            if (s.type === 'boolean') {
                const toggleLabel = document.createElement('label');
                toggleLabel.className = 'slider-toggle';
                
                input = document.createElement('input');
                input.type = 'checkbox';
                input.checked = s.value === 'true' || s.value === true;
                
                const thumb = document.createElement('span');
                thumb.className = 'slider-thumb';
                
                toggleLabel.appendChild(input);
                toggleLabel.appendChild(thumb);
                div.appendChild(toggleLabel);
            } else if (s.type === 'color') {
                const wrap = document.createElement('div');
                wrap.className = 'color-picker-wrap';
                
                const preview = document.createElement('div');
                preview.className = 'color-preview';
                preview.style.backgroundColor = s.value || '#000000';
                
                const picker = document.createElement('input');
                picker.type = 'color';
                picker.className = 'hidden';
                picker.value = s.value || '#000000';
                
                input = document.createElement('input');
                input.type = 'text';
                input.className = 'custom-setting-input w-full bg-grey-100 dark:bg-grey-950 dark:text-white border-none rounded p-2 text-sm';
                input.value = s.value || '';
                
                preview.onclick = () => picker.click();
                picker.oninput = (e) => {
                    input.value = e.target.value;
                    preview.style.backgroundColor = e.target.value;
                    setDirty(true);
                    debouncedUpdatePreview();
                };
                input.oninput = (e) => {
                    preview.style.backgroundColor = e.target.value;
                    picker.value = e.target.value;
                    setDirty(true);
                    debouncedUpdatePreview();
                };

                wrap.appendChild(preview);
                wrap.appendChild(picker);
                wrap.appendChild(input);
                div.appendChild(wrap);
            } else if (s.type === 'select') {
                input = document.createElement('select');
                input.className = 'custom-setting-input w-full text-sm font-bold cursor-pointer';
                if (s.options) {
                    s.options.forEach(opt => {
                        const o = document.createElement('option');
                        o.value = opt;
                        o.innerText = opt;
                        if (opt === s.value) o.selected = true;
                        input.appendChild(o);
                    });
                }
            } else {
                input = document.createElement('input');
                input.type = 'text';
                input.className = 'custom-setting-input w-full bg-grey-100 dark:bg-grey-950 dark:text-white border-none rounded p-2 text-sm';
                input.value = s.value || '';
            }

            if (input) {
                input.dataset.key = s.key;
                input.onchange = () => {
                    setDirty(true);
                    debouncedUpdatePreview();
                };
                if (input.tagName === 'INPUT' && input.type !== 'checkbox') {
                    input.oninput = () => {
                        setDirty(true);
                        debouncedUpdatePreview();
                    };
                }
                if (s.type !== 'color' && s.type !== 'boolean') div.appendChild(input);
                
                // Add class for selection
                input.classList.add('custom-setting-input');
            }

            container.appendChild(div);
        });
    }

    let previewTimeout;
    function debouncedUpdatePreview() {
        clearTimeout(previewTimeout);
        previewTimeout = setTimeout(updatePreview, 500);
    }

    async function updatePreview() {
        const params = new URLSearchParams();
        
        // Brand settings
        const brandKeys = ['accent_color', 'title', 'description', 'icon', 'logo', 'cover_image'];
        brandKeys.forEach(k => {
            const el = document.getElementById(`brand-${k}`);
            if (el) {
                const keyMap = {
                    'accent_color': 'c',
                    'description': 'd',
                    'icon': 'icon',
                    'logo': 'logo',
                    'cover_image': 'cover'
                };
                const paramKey = keyMap[k] || k;
                if (el.value) params.append(paramKey, el.value);
            }
        });
        
        // Announcement settings
        const annContent = document.getElementById('announcement-content').value;
        const annBg = document.getElementById('announcement-background').value;
        const annVis = Array.from(document.querySelectorAll('.announcement-vis-input'))
            .filter(i => i.checked)
            .map(i => i.id.replace('announcement-vis-', ''));
        
        if (annContent) params.append('announcement_content', annContent);
        if (annBg) params.append('announcement_background', annBg);
        if (annVis.length > 0) params.append('announcement_visibility', JSON.stringify(annVis));

        // Custom settings
        const customSettings = {};
        document.querySelectorAll('.custom-setting-input').forEach(input => {
            let value = input.value;
            if (input.type === 'checkbox') value = input.checked ? 'true' : 'false';
            customSettings[input.dataset.key] = value;
        });
        if (Object.keys(customSettings).length > 0) {
            params.append('custom', JSON.stringify(customSettings));
        }

        const previewData = params.toString();
        
        // Reload iframe with header using fetch and srcdoc
        try {
            // Get current path from iframe if possible, fallback to /
            let currentPath = '/';
            if (activeTab === 'post' && firstPostUrl) {
                currentPath = firstPostUrl;
            } else if (activeTab === 'homepage') {
                currentPath = '/';
            } else {
                try {
                    const iframePath = previewIframe.contentWindow.location.pathname;
                    if (iframePath && iframePath !== 'srcdoc' && iframePath !== 'blank' && !iframePath.startsWith('about:')) {
                        currentPath = iframePath;
                    }
                } catch (e) {
                    // Cross-origin or other error
                }
            }

            const resp = await fetch(currentPath, {
                headers: {
                    'x-ghost-preview': previewData
                }
            });
            const html = await resp.text();
            
            // Inject a <base> tag to fix relative links since we are using srcdoc
            const parser = new DOMParser();
            const doc = parser.parseFromString(html, 'text/html');
            if (!doc.querySelector('base')) {
                const base = doc.createElement('base');
                base.href = window.location.origin + '/';
                doc.head.insertBefore(base, doc.head.firstChild);
            }
            
            previewIframe.srcdoc = doc.documentElement.outerHTML;
        } catch (e) {
            console.error('Preview reload failed:', e);
        }
    }

    // Save
    saveBtn.onclick = async () => {
        if (dirty) {
            saveBtn.disabled = true;
            saveBtn.innerText = 'Saving...';
            if (activeTab === 'files') {
                await saveFile();
            } else if (['site', 'post'].includes(activeTab)) {
                await saveSettings();
            } else if (activeTab === 'homepage') {
                await saveHomepage();
            } else if (activeTab === 'brand') {
                await saveBrand();
            } else if (activeTab === 'announcement') {
                await saveAnnouncements();
            }
        }
    };

    function refreshPreview() {
        // Just call updatePreview to refresh the iframe with latest (now saved) values
        // This avoids the 'blanking' issue caused by clearing srcdoc and helps maintain the correct path context.
        updatePreview();
    }

    async function saveFile() {
        try {
            const content = editor.getValue();
            const resp = await fetch('/ghost/api/admin/themes/files/', {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({
                    file: { path: currentPath, content: content }
                })
            });
            if (resp.ok) {
                showSuccess();
                refreshPreview();
            }
        } catch (e) {
            alert('Error saving file: ' + e.message);
            saveBtn.innerText = 'Save';
        }
    }

    async function saveSettings() {
        const settings = [];
        document.querySelectorAll('.custom-setting-input').forEach(input => {
            let value = input.value;
            if (input.type === 'checkbox') value = input.checked ? 'true' : 'false';
            settings.push({
                key: input.dataset.key,
                value: value
            });
        });
        
        try {
            const resp = await fetch('/ghost/api/admin/custom_theme_settings', {
                method: 'PUT',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ custom_theme_settings: settings })
            });
            if (resp.ok) {
                showSuccess();
                refreshPreview();
            }
        } catch (e) {
            alert('Error saving settings: ' + e.message);
            saveBtn.innerText = 'Save';
        }
    }

    async function saveBrand() {
        const keys = ['title', 'description', 'accent_color', 'icon', 'logo', 'cover_image'];
        const settings = [];
        
        keys.forEach(key => {
            const el = document.getElementById(`brand-${key}`);
            if (el) {
                settings.push({ key: key, value: el.value });
            }
        });

        try {
            const resp = await fetch('/ghost/api/admin/settings/', {
                method: 'PUT',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ settings })
            });
            if (resp.ok) {
                showSuccess();
                refreshPreview();
            }
        } catch (e) {
            alert('Error saving brand: ' + e.message);
            saveBtn.innerText = 'Save';
        }
    }

    function showSuccess() {
        setDirty(false);
        saveBtn.innerText = 'Saved!';
        setTimeout(() => saveBtn.innerText = 'Save', 2000);
    }

    // Brand Interactivity
    const accentPicker = document.getElementById('brand-accent_color-picker');
    const accentPreview = document.getElementById('brand-accent_color-preview');
    const accentInput = document.getElementById('brand-accent_color');

    if (accentPreview) {
        accentPreview.onclick = () => accentPicker.click();
        accentPicker.oninput = (e) => {
            accentInput.value = e.target.value;
            accentPreview.style.backgroundColor = e.target.value;
            setDirty(true);
            debouncedUpdatePreview();
        };
        accentInput.oninput = (e) => {
            accentPreview.style.backgroundColor = e.target.value;
            accentPicker.value = e.target.value;
            setDirty(true);
            debouncedUpdatePreview();
        };
    }

    document.querySelectorAll('.brand-input').forEach(el => {
        el.oninput = () => {
            setDirty(true);
            // Dynamic previews for URL fields
            if (el.id === 'brand-icon') updateBrandImageUI('icon', el.value);
            if (el.id === 'brand-logo') updateBrandImageUI('logo', el.value);
            if (el.id === 'brand-cover_image') updateBrandImageUI('cover_image', el.value);
            debouncedUpdatePreview();
        };
    });

    let currentUploadType = null;

    window.triggerSettingImageUpload = function(type) {
        currentUploadType = type;
        document.getElementById('setting-image-upload-input').click();
    };

    window.handleSettingImageFile = async function(event) {
        const file = event.target.files[0];
        if (!file || !currentUploadType) return;

        const formData = new FormData();
        formData.append('file', file);
        formData.append('purpose', currentUploadType);

        try {
            const response = await fetch('/ghost/api/admin/images/upload', {
                method: 'POST',
                body: formData
            });

            const result = await response.json();
            if (result.images && result.images[0]) {
                const imageUrl = result.images[0].url;
                const inputId = (currentUploadType === 'cover_image') ? 'brand-cover_image' : `brand-${currentUploadType}`;
                const input = document.getElementById(inputId);
                if (input) {
                    input.value = imageUrl;
                    setDirty(true);
                    updateBrandImageUI(currentUploadType, imageUrl);
                    debouncedUpdatePreview();
                }
            }
        } catch (error) {
            console.error('Image upload failed:', error);
            alert('Image upload failed. Please try again.');
        } finally {
            event.target.value = ''; // Reset input
        }
    };

    window.deleteSettingImage = function(event, type) {
        if (event) event.stopPropagation();
        const inputId = (type === 'cover_image') ? 'brand-cover_image' : `brand-${type}`;
        const input = document.getElementById(inputId);
        if (input) {
            input.value = '';
            setDirty(true);
            updateBrandImageUI(type, '');
            debouncedUpdatePreview();
        }
    };

    function updateBrandImageUI(type, url) {
        let previewId;
        if (type === 'icon') previewId = 'brand-icon-preview';
        else if (type === 'logo') previewId = 'brand-logo-preview';
        else if (type === 'cover_image') previewId = 'brand-cover-preview';

        const preview = document.getElementById(previewId);
        if (!preview) return;

        preview.style.backgroundImage = url ? `url('${url}')` : 'none';
        
        // Update the "Add" placeholder / delete button
        if (url) {
            const addPlaceholder = preview.querySelector('.image-setting-preview-add');
            if (addPlaceholder) addPlaceholder.remove();
            
            if (!preview.querySelector('.image-delete')) {
                const deleteBtn = document.createElement('button');
                deleteBtn.className = 'image-action image-delete';
                deleteBtn.type = 'button';
                deleteBtn.title = `Delete ${type}`;
                deleteBtn.onclick = (e) => deleteSettingImage(e, type);
                deleteBtn.innerHTML = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M3 6h18m-2 0v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6m3 0V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2"></path></svg>';
                preview.appendChild(deleteBtn);
            }
        } else {
            const deleteBtn = preview.querySelector('.image-delete');
            if (deleteBtn) deleteBtn.remove();
            
            if (!preview.querySelector('.image-setting-preview-add')) {
                const addPlaceholder = document.createElement('div');
                addPlaceholder.className = 'image-setting-preview-add';
                const text = type === 'icon' ? 'Add' : (type === 'logo' ? 'Add logo' : 'Add cover image');
                const fontSize = type === 'icon' ? 'text-[10px]' : 'text-xs';
                addPlaceholder.innerHTML = `
                    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="18" height="18" rx="2" ry="2"></rect><circle cx="8.5" cy="8.5" r="1.5"></circle><polyline points="21 15 16 10 5 21"></polyline></svg>
                    <span class="${fontSize} font-bold uppercase">${text}</span>
                `;
                preview.appendChild(addPlaceholder);
            }
        }
    }

    document.querySelectorAll('.announcement-input, .announcement-vis-input').forEach(el => {
        const eventType = el.tagName === 'SELECT' || el.type === 'checkbox' ? 'change' : 'input';
        el.addEventListener(eventType, () => {
            setDirty(true);
            debouncedUpdatePreview();
        });
    });

    // Homepage settings
    const homepageTypeSelect = document.getElementById('homepage-type');
    const homepagePageSelector = document.getElementById('homepage-page-selector');
    const homepagePageSlugSelect = document.getElementById('homepage-page-slug');

    if (homepageTypeSelect) {
        homepageTypeSelect.addEventListener('change', () => {
            setDirty(true);
            if (homepageTypeSelect.value === 'page') {
                homepagePageSelector.classList.remove('hidden');
            } else {
                homepagePageSelector.classList.add('hidden');
            }
            debouncedUpdatePreview();
        });
    }

    if (homepagePageSlugSelect) {
        homepagePageSlugSelect.addEventListener('change', () => {
            setDirty(true);
            debouncedUpdatePreview();
        });
    }

    async function saveHomepage() {
        const homepageType = document.getElementById('homepage-type').value;
        const homepagePageSlug = document.getElementById('homepage-page-slug').value;

        const settings = [
            { key: 'homepage_type', value: homepageType },
            { key: 'homepage_page_slug', value: homepagePageSlug || null }
        ];

        // Also save any custom settings on the homepage tab
        document.querySelectorAll('#tab-homepage .custom-setting-input').forEach(input => {
            let value = input.value;
            if (input.type === 'checkbox') value = input.checked ? 'true' : 'false';
            settings.push({ key: input.dataset.key, value: value });
        });

        try {
            // Save homepage settings via site settings API
            const resp = await fetch('/ghost/api/admin/settings/', {
                method: 'PUT',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ settings: settings.slice(0, 2) })
            });

            // Save custom settings if any
            const customSettings = settings.slice(2);
            if (customSettings.length > 0) {
                await fetch('/ghost/api/admin/custom_theme_settings', {
                    method: 'PUT',
                    headers: { 'Content-Type': 'application/json' },
                    body: JSON.stringify({ custom_theme_settings: customSettings })
                });
            }

            if (resp.ok) {
                showSuccess();
                refreshPreview();
            }
        } catch (e) {
            alert('Error saving homepage settings: ' + e.message);
            saveBtn.innerText = 'Save';
        }
    }

    async function saveAnnouncements() {
        const annContent = document.getElementById('announcement-content').value;
        const annBg = document.getElementById('announcement-background').value;
        const annVis = Array.from(document.querySelectorAll('.announcement-vis-input'))
            .filter(i => i.checked)
            .map(i => i.id.replace('announcement-vis-', ''));

        const settings = [
            { key: 'announcement_content', value: annContent },
            { key: 'announcement_background', value: annBg },
            { key: 'announcement_visibility', value: annVis }
        ];

        try {
            const resp = await fetch('/ghost/api/admin/settings/', {
                method: 'PUT',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ settings })
            });
            if (resp.ok) {
                showSuccess();
                refreshPreview();
            }
        } catch (e) {
            alert('Error saving announcements: ' + e.message);
            saveBtn.innerText = 'Save';
        }
    }

    // Global Keyboard Shortcuts
    document.addEventListener('keydown', (e) => {
        // Cmd/Ctrl + S
        if ((e.metaKey || e.ctrlKey) && e.key === 's') {
            e.preventDefault();
            if (!saveBtn.disabled) {
                saveBtn.click();
            }
        }
    });

    setDirty(false);
})();
