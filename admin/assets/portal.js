(function() {
    const previewIframe = document.getElementById('portal-preview-iframe');
    const saveBtn = document.getElementById('save-portal-settings');
    const backLink = document.getElementById('portal-back-link');
    let dirty = false;

    function getPreviewUrl() {
        const hashParams = new URLSearchParams();
        const scriptEl = document.getElementById('portal-settings-script');
        const accentColor = scriptEl ? scriptEl.dataset.accentColor : '#25073c';
        const icon = scriptEl ? scriptEl.dataset.icon : '';
        const logo = scriptEl ? scriptEl.dataset.logo : '';
        
        // General settings
        const portal_name = document.getElementById('portal_name').checked;
        hashParams.set('name', portal_name ? 'true' : 'false');

        const portal_button = document.getElementById('portal_button').checked;
        hashParams.set('button', portal_button ? 'true' : 'false');

        const portal_button_style = document.getElementById('portal_button_style').value;
        hashParams.set('buttonStyle', portal_button_style);

        const portal_button_signup_text = document.getElementById('portal_button_signup_text').value;
        hashParams.set('signupButtonText', portal_button_signup_text);

        // Tiers and Prices
        const checkedTiers = Array.from(document.querySelectorAll('.tier-visibility-toggle:checked'));
        const activeTierIds = checkedTiers.map(el => el.dataset.tierId).join(',');
        hashParams.set('portalProducts', activeTierIds);

        const hasFree = checkedTiers.some(el => el.dataset.tierName.toLowerCase() === 'free');
        hashParams.set('isFree', hasFree ? 'true' : 'false');
        
        const hasPaid = checkedTiers.some(el => el.dataset.tierName.toLowerCase() !== 'free');
        hashParams.set('isMonthly', hasPaid ? 'true' : 'false');
        hashParams.set('isYearly', hasPaid ? 'true' : 'false');

        const prices = [];
        if (hasFree) prices.push('free');
        if (hasPaid) {
            prices.push('monthly');
            prices.push('yearly');
        }
        hashParams.set('portalPrices', prices.join(','));

        // Ghost Portal specific params
        hashParams.set('page', 'signup');
        hashParams.set('buttonIcon', 'icon-1');
        hashParams.set('membersSignupAccess', 'all');
        hashParams.set('allowSelfSignup', 'true');
        hashParams.set('signupTermsHtml', '');
        hashParams.set('signupCheckboxRequired', 'false');
        hashParams.set('portalDefaultPlan', 'yearly');
        hashParams.set('accentColor', accentColor);
        hashParams.set('disableBackground', 'false');

        if (icon) hashParams.set('icon', icon);
        if (logo) hashParams.set('logo', logo);

        return `/?v=modal-portal-settings#/portal/preview?${hashParams.toString()}`;
    }

    function updatePreview() {
        const url = getPreviewUrl();
        previewIframe.src = url;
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
        const href = backLink.getAttribute('data-href') || backLink.getAttribute('href');
        window.location.href = href;
    }

    function handleLeave(e) {
        if (dirty) {
            e.preventDefault();
            e.stopPropagation();

            // Move modal to body if needed so it's not trapped in a nested layout
            const modal = document.getElementById('unsaved-changes-modal');
            if (modal && modal.parentElement !== document.body) {
                document.body.appendChild(modal);
            }

            if (window.showUnsavedChangesModal) {
                window.showUnsavedChangesModal(navigateAway);
            } else if (confirm('You have unsaved changes. Are you sure you want to leave?')) {
                navigateAway();
            }
            return false;
        }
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

    // Tab switching
    document.querySelectorAll('.tab-btn').forEach(btn => {
        btn.onclick = () => {
            document.querySelectorAll('.tab-btn').forEach(b => b.classList.remove('active'));
            btn.classList.add('active');
            
            const tab = btn.dataset.tab;
            document.getElementById('signup-settings').classList.add('hidden');
            document.getElementById('look-and-feel-settings').classList.add('hidden');
            document.getElementById('account-settings').classList.add('hidden');
            
            document.getElementById(`${tab}-settings`).classList.remove('hidden');
        };
    });

    // Event listeners for changes
    document.querySelectorAll('.portal-setting-toggle, .portal-setting-select, .portal-setting-input, .tier-visibility-toggle').forEach(el => {
        el.onchange = () => {
            setDirty(true);
            updatePreview();
        };
        if (el.tagName === 'INPUT' && el.type === 'text') {
            el.oninput = () => {
                setDirty(true);
            }
        }
    });

    // Special case for style dropdown to hide/show text box
    const styleSelect = document.getElementById('portal_button_style');
    if (styleSelect) {
        styleSelect.onchange = (e) => {
            const val = e.target.value;
            const container = document.getElementById('signup-button-text-container');
            if (container) {
                if (val === 'icon-only') {
                    container.classList.add('hidden');
                } else {
                    container.classList.remove('hidden');
                }
            }
            setDirty(true);
            updatePreview();
        };
    }

    saveBtn.onclick = async () => {
        const settings = [];
        const keys = [
            'portal_name', 
            'portal_button', 
            'portal_button_style', 
            'portal_button_signup_text'
        ];
        
        keys.forEach(key => {
            const el = document.getElementById(key);
            if (!el) return;
            let value;
            if (el.type === 'checkbox') {
                value = el.checked ? 'true' : 'false';
            } else {
                value = el.value;
            }
            settings.push({ key, value });
        });

        const tierUpdates = [];
        document.querySelectorAll('.tier-visibility-toggle').forEach(el => {
            tierUpdates.push({
                id: el.dataset.tierId,
                name: el.dataset.tierName,
                visibility: el.checked ? 'public' : 'none'
            });
        });

        try {
            saveBtn.disabled = true;
            saveBtn.innerText = 'Saving...';

            const settingsResp = await fetch('/ghost/api/admin/settings/', {
                method: 'PUT',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ settings })
            });

            if (!settingsResp.ok) throw new Error('Failed to save settings');

            for (const tier of tierUpdates) {
                const tierResp = await fetch(`/ghost/api/admin/tiers/${tier.id}`, {
                    method: 'PUT',
                    headers: { 'Content-Type': 'application/json' },
                    body: JSON.stringify({ tiers: [tier] })
                });
                if (!tierResp.ok) throw new Error(`Failed to save tier ${tier.id}`);
            }

            setDirty(false);
            saveBtn.innerText = 'Saved!';
            
            setTimeout(() => {
                saveBtn.innerText = 'Save';
            }, 2000);

        } catch (e) {
            console.error(e);
            alert('Error: ' + e.message);
            saveBtn.disabled = false;
            saveBtn.innerText = 'Save';
        }
    };
    // Initial update
    updatePreview();
})();
