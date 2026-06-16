(function() {
    let tiers = [];
    let currencies = [];
    let modalBenefits = [];
    let currentTierId = null;
    let modalDirty = false;

    async function fetchTiers() {
        try {
            console.log('Tiers: Fetching from API...');
            const response = await fetch('/ghost/api/admin/tiers');
            const data = await response.json();
            console.log('Tiers: Data received:', data);
            tiers = data.tiers || [];
            renderTiers();
        } catch (e) {
            console.error('Tiers: Failed to fetch:', e);
        }
    }

    async function fetchCurrencies() {
        try {
            const response = await fetch('/ghost/api/admin/currencies');
            const data = await response.json();
            currencies = data.currencies || [];
            populateCurrencyDropdown();
        } catch (e) {
            console.error('Tiers: Failed to fetch currencies:', e);
        }
    }

    function populateCurrencyDropdown() {
        const select = document.getElementById('tier-modal-currency');
        if (!select) return;
        
        // Keep USD if present, otherwise clear and add from API
        select.innerHTML = '';
        currencies.forEach(c => {
            const opt = document.createElement('option');
            opt.value = c.iso_code;
            opt.text = c.iso_code; // Only show the ISO code as requested
            if (c.iso_code === 'USD') opt.selected = true;
            select.appendChild(opt);
        });
        
        // Ensure default if currencies failed to load
        if (select.options.length === 0) {
            const opt = document.createElement('option');
            opt.value = 'USD';
            opt.text = 'USD';
            opt.selected = true;
            select.appendChild(opt);
        }
    }

    function renderTiers() {
        const activeContainer = document.getElementById('active-tiers-content');
        const archivedContainer = document.getElementById('archived-tiers-content');
        
        if (!activeContainer || !archivedContainer) return;

        activeContainer.innerHTML = '';
        archivedContainer.innerHTML = '';

        const activeTiers = tiers.filter(t => t.active);
        const archivedTiers = tiers.filter(t => !t.active);

        console.log(`Tiers: Rendering ${activeTiers.length} active and ${archivedTiers.length} archived`);

        activeTiers.forEach(tier => {
            const card = createTierCard(tier);
            card.onclick = () => openTierModal(tier);
            activeContainer.appendChild(card);
        });

        // Add tier button
        const addBtn = document.createElement('button');
        addBtn.className = 'group/tiercard flex cursor-pointer flex-col items-start justify-between gap-4 self-stretch rounded-sm border border-transparent bg-grey-100 dark:bg-grey-950 p-4 transition-all hover:border-grey-100 hover:bg-grey-75 hover:shadow-sm dark:hover:bg-grey-900 dark:hover:border-grey-800 min-[900px]:min-h-[200px] group';
        addBtn.type = 'button';
        addBtn.innerHTML = `
            <div class="flex h-full w-full flex-col items-center justify-center">
                <div class="flex flex-col items-center justify-center">
                    <div class="translate-y-[15px] transition-all group-hover:translate-y-0 text-green">
                        <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" class="pointer-events-none w-5 h-5">
                            <line x1="0.75" y1="12" x2="23.25" y2="12" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.5px"></line>
                            <line x1="12" y1="0.75" x2="12" y2="23.25" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.5px"></line>
                        </svg>
                    </div>
                    <div class="mt-2 translate-y-[-10px] text-sm font-semibold text-green opacity-0 transition-all group-hover:translate-y-0 group-hover:opacity-100">Add tier</div>
                </div>
            </div>
        `;
        addBtn.onclick = () => openTierModal();
        activeContainer.appendChild(addBtn);

        archivedTiers.forEach(tier => {
            const card = createTierCard(tier);
            card.onclick = () => openTierModal(tier);
            archivedContainer.appendChild(card);
        });
    }

    function createTierCard(tier) {
        const card = document.createElement('div');
        card.className = 'group/tiercard flex cursor-pointer flex-col items-start justify-between gap-4 self-stretch rounded-sm border border-transparent bg-grey-100 dark:bg-grey-950 p-4 transition-all hover:border-grey-100 hover:bg-grey-75 hover:shadow-sm dark:hover:bg-grey-900 dark:hover:border-grey-800 min-[900px]:min-h-[200px]';
        
        const currency = tier.currency || 'USD';
        const symbol = currencies.find(c => c.iso_code === currency)?.symbol || '$';

        card.innerHTML = `
            <div class="w-full grow">
                <div class="text-[1.65rem] font-bold leading-tight tracking-tight text-black dark:text-white">${tier.name}</div>
                <div class="mt-2 flex items-baseline text-black dark:text-white">
                    <span class="ml-1 translate-y-[-3px] text-md font-bold uppercase">${symbol}</span>
                    <span class="text-xl font-bold tracking-tighter">${Math.round((tier.monthly_price || 0) / 100)}</span>
                    ${tier.monthly_price > 0 || tier.type === 'paid' ? `<span class="text-sm text-grey-700 dark:text-grey-500">/${currency.toLowerCase()} month</span>` : ''}
                </div>
                <div class="mt-2 line-clamp-2 text-[1.4rem] font-medium text-grey-700 dark:text-grey-400">
                    ${tier.description || '<span class="opacity-30">No description</span>'}
                </div>
            </div>
        `;
        return card;
    }

    function switchTiersTab(tabId) {
        const activeTabBtn = document.getElementById('active-tiers-tab');
        const archivedTabBtn = document.getElementById('archived-tiers-tab');
        const activeContent = document.getElementById('active-tiers-content');
        const archivedContent = document.getElementById('archived-tiers-content');

        if (!activeTabBtn || !archivedTabBtn) return;

        if (tabId === 'active-tiers') {
            activeTabBtn.setAttribute('data-state', 'active');
            activeTabBtn.ariaSelected = 'true';
            archivedTabBtn.setAttribute('data-state', 'inactive');
            archivedTabBtn.ariaSelected = 'false';
            activeContent.classList.remove('hidden');
            archivedContent.classList.add('hidden');
        } else {
            activeTabBtn.setAttribute('data-state', 'inactive');
            activeTabBtn.ariaSelected = 'false';
            archivedTabBtn.setAttribute('data-state', 'active');
            archivedTabBtn.ariaSelected = 'true';
            activeContent.classList.add('hidden');
            archivedContent.classList.remove('hidden');
        }
    }

    function openTierModal(tier = null) {
        const modal = document.getElementById('new-tier-modal');
        if (!modal) return;
        
        currentTierId = tier ? tier.id : null;
        modal.classList.remove('hidden');
        document.body.style.overflow = 'hidden';
        
        const titleEl = document.getElementById('tier-modal-title');
        titleEl.innerText = tier ? 'Edit tier' : 'New tier';

        if (tier) {
            document.getElementById('tier-modal-name').value = tier.name || '';
            document.getElementById('tier-modal-description').value = tier.description || '';
            document.getElementById('tier-modal-monthly').value = Math.round((tier.monthly_price || 0) / 100);
            document.getElementById('tier-modal-yearly').value = Math.round((tier.yearly_price || 0) / 100);
            document.getElementById('tier-modal-welcome-url').value = tier.welcome_page_url || '';
            document.getElementById('tier-modal-trial-days').value = tier.trial_days || 0;
            
            const currencySelect = document.getElementById('tier-modal-currency');
            if (currencySelect) currencySelect.value = tier.currency || 'USD';
            
            const trialToggle = document.getElementById('tier-modal-trial-toggle');
            if (tier.trial_days > 0) {
                trialToggle.setAttribute('data-state', 'checked');
                const thumb = trialToggle.querySelector('span');
                if (thumb) thumb.setAttribute('data-state', 'checked');
                document.getElementById('tier-modal-trial-container').classList.remove('opacity-50', 'pointer-events-none');
            } else {
                trialToggle.setAttribute('data-state', 'unchecked');
                const thumb = trialToggle.querySelector('span');
                if (thumb) thumb.setAttribute('data-state', 'unchecked');
                document.getElementById('tier-modal-trial-container').classList.add('opacity-50', 'pointer-events-none');
            }
            
            // Archive button logic
            const archiveContainer = document.getElementById('archive-tier-container');
            const archiveBtn = document.getElementById('tier-modal-archive');
            if (tier.name.toLowerCase() === 'free' || tier.type === 'free') {
                archiveContainer.classList.add('hidden');
            } else {
                archiveContainer.classList.remove('hidden');
                archiveBtn.innerText = tier.active ? 'Archive tier' : 'Activate tier';
                archiveBtn.onclick = () => toggleTierActive(tier);
            }

            modalBenefits = tier.benefits || [];
            updateBenefitsList();
        } else {
            resetTierModal();
        }
        updatePreview();
        modalDirty = false; // Reset after initial update
    }

    async function toggleTierActive(tier) {
        const action = tier.active ? 'archive' : 'activate';
        if (!confirm(`Are you sure you want to ${action} this tier?`)) return;
        
        const payload = {
            tiers: [{
                ...tier,
                active: tier.active ? 0 : 1
            }]
        };

        try {
            const response = await fetch(`/ghost/api/admin/tiers/${tier.id}`, {
                method: 'PUT',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify(payload)
            });
            if (response.ok) {
                closeTierModal();
                fetchTiers();
            } else {
                alert('Failed to update tier status');
            }
        } catch (e) {
            console.error(e);
            alert('Error updating tier');
        }
    }

    function closeTierModal() {
        if (modalDirty) {
            if (window.showUnsavedChangesModal) {
                window.showUnsavedChangesModal(() => {
                    modalDirty = false;
                    actuallyCloseTierModal();
                });
                return;
            } else if (!confirm('You have unsaved changes. Are you sure you want to leave?')) {
                return;
            }
        }
        actuallyCloseTierModal();
    }

    function actuallyCloseTierModal() {
        const modal = document.getElementById('new-tier-modal');
        if (modal) {
            modal.classList.add('hidden');
            document.body.style.overflow = '';
            modalDirty = false;
        }
    }

    window.closeTierModal = closeTierModal;
    window.actuallyCloseTierModal = actuallyCloseTierModal;

    function resetTierModal() {
        document.getElementById('tier-modal-name').value = '';
        document.getElementById('tier-modal-description').value = '';
        document.getElementById('tier-modal-monthly').value = '5';
        document.getElementById('tier-modal-yearly').value = '50';
        document.getElementById('tier-modal-welcome-url').value = '';
        document.getElementById('tier-modal-trial-days').value = '0';
        
        const currencySelect = document.getElementById('tier-modal-currency');
        if (currencySelect) currencySelect.value = 'USD';
        
        const archiveContainer = document.getElementById('archive-tier-container');
        if (archiveContainer) archiveContainer.classList.add('hidden');
        
        const trialToggle = document.getElementById('tier-modal-trial-toggle');
        if (trialToggle) {
            trialToggle.setAttribute('data-state', 'unchecked');
            const thumb = trialToggle.querySelector('span');
            if (thumb) thumb.setAttribute('data-state', 'unchecked');
            document.getElementById('tier-modal-trial-container').classList.add('opacity-50', 'pointer-events-none');
        }
        modalBenefits = [];
        updateBenefitsList();
        updatePreview();
    }

    function updateBenefitsList() {
        const list = document.getElementById('tier-modal-benefits-list');
        if (!list) return;
        list.innerHTML = '';
        modalBenefits.forEach((benefit, index) => {
            const div = document.createElement('div');
            div.className = 'flex items-center gap-2 bg-grey-50 dark:bg-grey-950 border border-grey-200 dark:border-grey-800 rounded px-3 py-2 text-black dark:text-white';
            div.innerHTML = `
                <span class="flex-grow">${benefit}</span>
                <button class="text-grey-500 hover:text-red transition-colors" type="button">
                    <svg xmlns="http://www.w3.org/2000/svg" class="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12"></path></svg>
                </button>
            `;
            const removeBtn = div.querySelector('button');
            removeBtn.onclick = () => {
                modalBenefits.splice(index, 1);
                updateBenefitsList();
                updatePreview();
            };
            list.appendChild(div);
        });
    }

    function updatePreview() {
        const nameEl = document.getElementById('tier-modal-name');
        const descEl = document.getElementById('tier-modal-description');
        const monthlyEl = document.getElementById('tier-modal-monthly');
        const yearlyEl = document.getElementById('tier-modal-yearly');
        const toggleMonthly = document.getElementById('preview-toggle-monthly');
        const currencySelect = document.getElementById('tier-modal-currency');

        const name = (nameEl && nameEl.value) || 'Bronze';
        const description = (descEl && descEl.value) || 'Full access to premium content';
        const isMonthly = toggleMonthly && (toggleMonthly.classList.contains('text-black') || toggleMonthly.classList.contains('text-white'));
        const monthlyPrice = (monthlyEl && monthlyEl.value) || '0';
        const yearlyPrice = (yearlyEl && yearlyEl.value) || '0';
        
        const currencyCode = (currencySelect && currencySelect.value) || 'USD';
        const symbol = currencies.find(c => c.iso_code === currencyCode)?.symbol || '$';

        const previewName = document.getElementById('preview-name');
        const previewDesc = document.getElementById('preview-description');
        const previewPrice = document.getElementById('preview-price');
        const previewPeriod = document.getElementById('preview-period');
        const previewSymbol = document.getElementById('preview-currency-symbol');

        if (previewName) previewName.innerText = name;
        if (previewDesc) previewDesc.innerText = description;
        if (previewPrice) previewPrice.innerText = isMonthly ? monthlyPrice : yearlyPrice;
        if (previewPeriod) previewPeriod.innerText = isMonthly ? `/ ${currencyCode.toLowerCase()} month` : `/ ${currencyCode.toLowerCase()} year`;
        
        if (previewSymbol) previewSymbol.innerText = symbol;

        const previewBenefits = document.getElementById('preview-benefits');
        if (previewBenefits) {
            previewBenefits.innerHTML = '';
            modalBenefits.forEach(benefit => {
                const li = document.createElement('li');
                li.className = 'flex items-center text-sm font-medium';
                li.innerHTML = `
                    <svg class="w-4 h-4 text-green mr-2" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M5 13l4 4L19 7"></path></svg>
                    <span>${benefit}</span>
                `;
                previewBenefits.appendChild(li);
            });
        }
        // This is a bit aggressive but works for now: updatePreview is called on any input
        // We only want to set it dirty if it's NOT the initial load
        // But since we reset it in openTierModal call, this should be fine.
    }

    window.initTiers = function() {
        console.log('Tiers: initTiers called');
        const activeContainer = document.getElementById('active-tiers-content');
        if (activeContainer) {
            console.log('Tiers: Containers found, setting up listeners...');
            
            const activeTabBtn = document.getElementById('active-tiers-tab');
            const archivedTabBtn = document.getElementById('archived-tiers-tab');
            if (activeTabBtn) activeTabBtn.onclick = () => switchTiersTab('active-tiers');
            if (archivedTabBtn) archivedTabBtn.onclick = () => switchTiersTab('archived-tiers');

            const overlay = document.getElementById('new-tier-modal-overlay');
            const closeBtn = document.getElementById('tier-modal-close');
            const saveBtn = document.getElementById('tier-modal-save');
            const addBenefitBtn = document.getElementById('tier-modal-add-benefit');
            const trialToggle = document.getElementById('tier-modal-trial-toggle');
            const currencySelect = document.getElementById('tier-modal-currency');

            if (overlay) overlay.onclick = closeTierModal;
            if (closeBtn) closeBtn.onclick = closeTierModal;
            
            if (addBenefitBtn) {
                addBenefitBtn.onclick = () => {
                   const benefitInput = document.getElementById('tier-modal-benefit-input');
                   const val = benefitInput.value.trim();
                   if (val) {
                       modalDirty = true;
                       modalBenefits.push(val);
                       benefitInput.value = '';
                       updateBenefitsList();
                       updatePreview();
                   }
                };
            }

            if (trialToggle) {
                trialToggle.onclick = () => {
                    const state = trialToggle.getAttribute('data-state');
                    const newState = state === 'checked' ? 'unchecked' : 'checked';
                    trialToggle.setAttribute('data-state', newState);
                    
                    const thumb = trialToggle.querySelector('span');
                    if (thumb) thumb.setAttribute('data-state', newState);
                    
                    modalDirty = true;
                    const container = document.getElementById('tier-modal-trial-container');
                    if (newState === 'checked') {
                        container.classList.remove('opacity-50', 'pointer-events-none');
                    } else {
                        container.classList.add('opacity-50', 'pointer-events-none');
                    }
                };
            }

            const toggleMonthly = document.getElementById('preview-toggle-monthly');
            const toggleYearly = document.getElementById('preview-toggle-yearly');

            const setPreviewMonthly = (isActive) => {
                if (isActive) {
                    toggleMonthly.classList.add('text-black', 'dark:text-white');
                    toggleMonthly.classList.remove('text-grey-600', 'dark:text-grey-500');
                    toggleYearly.classList.remove('text-black', 'dark:text-white');
                    toggleYearly.classList.add('text-grey-600', 'dark:text-grey-500');
                } else {
                    toggleYearly.classList.add('text-black', 'dark:text-white');
                    toggleYearly.classList.remove('text-grey-600', 'dark:text-grey-500');
                    toggleMonthly.classList.remove('text-black', 'dark:text-white');
                    toggleMonthly.classList.add('text-grey-600', 'dark:text-grey-500');
                }
                updatePreview();
            };

            if (toggleMonthly) toggleMonthly.onclick = () => { setPreviewMonthly(true); modalDirty = true; };
            if (toggleYearly) toggleYearly.onclick = () => { setPreviewMonthly(false); modalDirty = true; };
            if (currencySelect) currencySelect.onchange = () => { updatePreview(); modalDirty = true; };

            ['tier-modal-name', 'tier-modal-description', 'tier-modal-monthly', 'tier-modal-yearly', 'tier-modal-welcome-url', 'tier-modal-trial-days'].forEach(id => {
                const el = document.getElementById(id);
                if (el) {
                    el.oninput = () => {
                        modalDirty = true;
                        updatePreview();
                    };
                }
            });

            if (saveBtn) {
               saveBtn.onclick = async () => {
                  const name = document.getElementById('tier-modal-name').value;
                  if (!name) return alert('Name is required');

                  const payload = {
                      tiers: [{
                          name: name,
                          description: document.getElementById('tier-modal-description').value,
                          monthly_price: (parseInt(document.getElementById('tier-modal-monthly').value) || 0) * 100,
                          yearly_price: (parseInt(document.getElementById('tier-modal-yearly').value) || 0) * 100,
                          trial_days: trialToggle.getAttribute('data-state') === 'checked' ? parseInt(document.getElementById('tier-modal-trial-days').value) || 0 : 0,
                          welcome_page_url: document.getElementById('tier-modal-welcome-url').value,
                          currency: document.getElementById('tier-modal-currency').value || 'USD',
                          active: 1,
                          type: 'paid',
                          visibility: 'public',
                          benefits: modalBenefits
                      }]
                  };

                  const url = currentTierId ? `/ghost/api/admin/tiers/${currentTierId}` : '/ghost/api/admin/tiers';
                  const method = currentTierId ? 'PUT' : 'POST';

                  if (currentTierId) {
                      const existing = tiers.find(t => t.id === currentTierId);
                      payload.tiers[0].active = existing ? existing.active : 1;
                      payload.tiers[0].type = existing ? existing.type : 'paid';
                      payload.tiers[0].visibility = existing ? existing.visibility : 'public';
                  }

                  try {
                      const response = await fetch(url, {
                          method: method,
                          headers: { 'Content-Type': 'application/json' },
                          body: JSON.stringify(payload)
                      });
                      if (response.ok) {
                          modalDirty = false;
                          closeTierModal();
                          fetchTiers();
                      } else {
                          const err = await response.json();
                          alert('Error: ' + (err.errors?.[0]?.message || 'Unknown error'));
                      }
                  } catch (e) {
                      console.error(e);
                      alert('Failed to save tier');
                  }
               };
            }

            fetchCurrencies();
            fetchTiers();

            // Stripe Connect Modal Logic
            const stripeBtn = document.querySelectorAll('[data-testid="stripe-connected"]');
            stripeBtn.forEach(btn => {
                btn.onclick = () => openStripeModal();
            });

            const stripeModal = document.getElementById('stripe-connect-modal');
            const stripeOverlay = document.getElementById('stripe-connect-modal-overlay');
            if (stripeOverlay) stripeOverlay.onclick = closeStripeModal;

            function openStripeModal() {
                if (!stripeModal) return;
                stripeModal.classList.remove('hidden');
                document.body.style.overflow = 'hidden';
                renderStripeModalContent();
            }

            function closeStripeModal() {
                if (stripeModal) {
                    stripeModal.classList.add('hidden');
                    document.body.style.overflow = '';
                }
            }

            function renderStripeModalContent(step = null) {
                const content = document.getElementById('stripe-modal-content');
                if (!content) return;

                const config = getStripeConfig();
                const isConnected = !!config.accountId;

                if (!step) {
                    step = isConnected ? 'connected' : 'start';
                }

                if (step === 'start') {
                    content.innerHTML = `
                        <div class="flex flex-col items-center text-center">
                            <div class="mb-6 flex items-center justify-center gap-4">
                                <div class="h-16 w-16 rounded-2xl bg-grey-100 flex items-center justify-center">
                                    <img src="/ghost/assets/img/orb-squircle.png" class="h-10 w-10" />
                                </div>
                                <div class="h-1px w-8 bg-grey-300"></div>
                                <div class="h-16 w-16 rounded-2xl bg-[#635BFF] flex items-center justify-center">
                                    <img src="/ghost/assets/img/stripe.svg" class="h-8 w-8 invert" />
                                </div>
                            </div>
                            <h2 class="text-3xl font-bold mb-4 text-black dark:text-white">Connect to Stripe</h2>
                            <p class="text-grey-700 dark:text-grey-400 mb-8 max-w-sm">
                                Connect your Stripe account to start accepting payments and manage your subscriptions.
                            </p>
                            <div class="flex flex-col w-full gap-3">
                                <button id="stripe-connect-btn" class="w-full bg-[#635BFF] text-white font-bold py-3 rounded-lg hover:opacity-90 transition-opacity" style="display: none;">Connect with Stripe</button>
                                <button id="stripe-manual-btn" class="text-sm text-grey-600 hover:text-black dark:hover:text-white transition-colors">Enter Stripe keys manually</button>
                            </div>
                            <button id="stripe-modal-close-btn" class="mt-8 text-grey-500 hover:text-black dark:hover:text-white transition-colors">Close</button>
                        </div>
                    `;
                } else if (step === 'connected') {
                    content.innerHTML = `
                        <div class="flex flex-col items-center text-center">
                            <div class="mb-6 flex items-center justify-center gap-4">
                                <div class="h-16 w-16 rounded-2xl bg-grey-100 flex items-center justify-center relative">
                                    <img src="/ghost/assets/img/orb-squircle.png" class="h-10 w-10" />
                                    <div class="absolute -bottom-1 -right-1 bg-green h-5 w-5 rounded-full border-4 border-white dark:border-grey-950 flex items-center justify-center">
                                        <svg class="w-3 h-3 text-white" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="3" d="M5 13l4 4L19 7"></path></svg>
                                    </div>
                                </div>
                                <div class="h-1px w-8 bg-grey-300"></div>
                                <div class="h-16 w-16 rounded-2xl bg-[#635BFF] flex items-center justify-center relative">
                                    <img src="/ghost/assets/img/stripe.svg" class="h-8 w-8 invert" />
                                    <div class="absolute -bottom-1 -right-1 bg-green h-5 w-5 rounded-full border-4 border-white dark:border-grey-950 flex items-center justify-center">
                                        <svg class="w-3 h-3 text-white" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="3" d="M5 13l4 4L19 7"></path></svg>
                                    </div>
                                </div>
                            </div>
                            <h2 class="text-3xl font-bold mb-2 text-black dark:text-white">Connected to Stripe!</h2>
                            <p class="text-green font-semibold mb-4">Successfully connected to ${config.displayName || 'Stripe'}</p>
                            <p class="text-grey-700 dark:text-grey-400 mb-8 max-w-sm text-sm">
                                Your publication is now set up to accept payments. You can manage your tiers and subscriptions in the settings.
                            </p>
                            <div class="bg-grey-50 dark:bg-grey-900 rounded-xl p-4 w-full text-left mb-8 border border-grey-100 dark:border-grey-800">
                                <div class="flex justify-between items-center mb-2">
                                    <span class="text-xs font-bold text-grey-500 uppercase">Stripe Account</span>
                                    <span class="text-xs bg-green/10 text-green px-2 py-0.5 rounded font-bold uppercase">${config.livemode ? 'Live' : 'Test Mode'}</span>
                                </div>
                                <div class="text-sm font-bold text-black dark:text-white">${config.accountId}</div>
                            </div>
                            <div class="flex flex-col w-full gap-3">
                                <button id="stripe-disconnect-btn" class="w-full border border-red text-red font-bold py-2 rounded-lg hover:bg-red hover:text-white transition-all text-sm">Disconnect Stripe</button>
                                <button id="stripe-save-close-btn" class="w-full bg-black dark:bg-white text-white dark:text-black font-bold py-3 rounded-lg hover:opacity-80 transition-opacity">Close</button>
                            </div>
                        </div>
                    `;
                } else if (step === 'manual') {
                    content.innerHTML = `
                        <div class="flex flex-col text-black dark:text-white text-left">
                            <h2 class="text-2xl font-bold mb-6">Enter Stripe Keys</h2>
                            <div class="space-y-4 mb-8">
                                <div>
                                    <label class="block text-xs font-bold text-grey-500 mb-1 uppercase text-left">Publishable Key</label>
                                    <input id="stripe-publishable-key" type="text" class="w-full bg-grey-50 dark:bg-grey-900 border border-grey-200 dark:border-grey-800 rounded-lg px-3 py-2 text-sm focus:border-green transition-colors dark:text-white" value="${config.publishableKey || ''}" placeholder="pk_test_...">
                                </div>
                                <div>
                                    <label class="block text-xs font-bold text-grey-500 mb-1 uppercase text-left">Secret Key</label>
                                    <input id="stripe-secret-key" type="password" class="w-full bg-grey-50 dark:bg-grey-900 border border-grey-200 dark:border-grey-800 rounded-lg px-3 py-2 text-sm focus:border-green transition-colors dark:text-white" value="${config.secretKey || ''}" placeholder="sk_test_...">
                                </div>
                            </div>
                            <div class="flex gap-3">
                                <button id="stripe-back-btn" class="flex-1 border border-grey-300 dark:border-grey-800 font-bold py-2 rounded-lg hover:border-grey-500 transition-colors">Back</button>
                                <button id="stripe-save-keys-btn" class="flex-1 bg-black dark:bg-white text-white dark:text-black font-bold py-2 rounded-lg hover:opacity-80 transition-opacity">Save Keys</button>
                            </div>
                        </div>
                    `;
                }

                attachStripeEventListeners();
            }

            function attachStripeEventListeners() {
                const connectBtn = document.getElementById('stripe-connect-btn');
                const manualBtn = document.getElementById('stripe-manual-btn');
                const backBtn = document.getElementById('stripe-back-btn');
                const saveKeysBtn = document.getElementById('stripe-save-keys-btn');
                const disconnectBtn = document.getElementById('stripe-disconnect-btn');
                const closeBtn = document.getElementById('stripe-modal-close-btn');
                const saveCloseBtn = document.getElementById('stripe-save-close-btn');

                if (connectBtn) connectBtn.onclick = () => alert('Stripe OAuth flow not implemented in this demo. Please use manual keys.');
                if (manualBtn) manualBtn.onclick = () => renderStripeModalContent('manual');
                if (backBtn) backBtn.onclick = () => renderStripeModalContent('start');
                if (closeBtn) closeBtn.onclick = closeStripeModal;
                if (saveCloseBtn) saveCloseBtn.onclick = closeStripeModal;

                if (saveKeysBtn) {
                    saveKeysBtn.onclick = async () => {
                        const pk = document.getElementById('stripe-publishable-key').value;
                        const sk = document.getElementById('stripe-secret-key').value;
                        if (!pk || !sk) return alert('Please enter both keys');

                        saveKeysBtn.innerText = 'Saving...';
                        saveKeysBtn.disabled = true;

                        const payload = {
                            settings: [
                                { key: 'stripe_publishable_key', value: pk },
                                { key: 'stripe_secret_key', value: sk },
                                { key: 'stripe_connect_account_id', value: 'acct_manual_' + Math.random().toString(36).substr(2, 9) }, // Dummy account ID
                                { key: 'stripe_connect_display_name', value: 'Manual Store' }
                            ]
                        };

                        try {
                            const response = await fetch('/ghost/api/admin/cartanzasettings', {
                                method: 'PUT',
                                headers: { 'Content-Type': 'application/json' },
                                body: JSON.stringify(payload)
                            });
                            if (response.ok) {
                                window.location.reload();
                            } else {
                                alert('Failed to save keys');
                                saveKeysBtn.innerText = 'Save Keys';
                                saveKeysBtn.disabled = false;
                            }
                        } catch (e) {
                            console.error(e);
                            alert('Error saving keys');
                            saveKeysBtn.innerText = 'Save Keys';
                            saveKeysBtn.disabled = false;
                        }
                    };
                }

                if (disconnectBtn) {
                    disconnectBtn.onclick = async () => {
                        if (!confirm('Are you sure you want to disconnect Stripe? This will disable all paid subscriptions.')) return;

                        disconnectBtn.innerText = 'Disconnecting...';
                        disconnectBtn.disabled = true;

                        const payload = {
                            settings: [
                                { key: 'stripe_publishable_key', value: null },
                                { key: 'stripe_secret_key', value: null },
                                { key: 'stripe_connect_account_id', value: null },
                                { key: 'stripe_connect_display_name', value: null }
                            ]
                        };

                        try {
                            const response = await fetch('/ghost/api/admin/cartanzasettings', {
                                method: 'PUT',
                                headers: { 'Content-Type': 'application/json' },
                                body: JSON.stringify(payload)
                            });
                            if (response.ok) {
                                window.location.reload();
                            } else {
                                alert('Failed to disconnect Stripe');
                                disconnectBtn.innerText = 'Disconnect Stripe';
                                disconnectBtn.disabled = false;
                            }
                        } catch (e) {
                            console.error(e);
                            alert('Error disconnecting Stripe');
                            disconnectBtn.innerText = 'Disconnect Stripe';
                            disconnectBtn.disabled = false;
                        }
                    };
                }
            }

            function getStripeConfig() {
                const el = document.getElementById('stripe-config');
                if (el) {
                    try {
                        return JSON.parse(el.value);
                    } catch (e) {
                        console.error('Failed to parse stripe config:', e);
                    }
                }
                return {};
            }
        }
    };

    // HTMX swap listener
    if (!window._tiersHtmxListenerAdded) {
        document.addEventListener('htmx:afterSwap', function() {
            if (document.getElementById('active-tiers-content')) {
                window.initTiers();
            }
        });
        window._tiersHtmxListenerAdded = true;
    }

    if (document.readyState === 'complete' || document.readyState === 'interactive') {
        window.initTiers();
    } else {
        document.addEventListener('DOMContentLoaded', window.initTiers);
    }

    window.onbeforeunload = function() {
        if (modalDirty) return 'You have unsaved changes. Are you sure you want to leave?';
    };
})();
