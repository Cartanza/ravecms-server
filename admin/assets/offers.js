// Offers Management
(function() {
    'use strict';

    let allOffers = [];
    let allTiers = [];
    let editingOfferId = null;
    let offerModalDirty = false;

    // ── helpers ──────────────────────────────────────────────────────
    function slugify(text) {
        return text.toString().toLowerCase().trim()
            .replace(/\s+/g, '-')
            .replace(/[^\w\-]+/g, '')
            .replace(/\-\-+/g, '-');
    }

    function currencySymbol(currency) {
        const symbols = { USD: '$', EUR: '€', GBP: '£', CAD: 'CA$', AUD: 'A$' };
        return symbols[currency] || currency + ' ';
    }

    function centsToDecimal(cents) {
        return (cents / 100).toFixed(2).replace(/\.00$/, '');
    }

    // ── Fetch tiers from the admin API ──────────────────────────────
    async function fetchTiers() {
        try {
            const resp = await fetch('/ghost/api/admin/tiers/?active=1');
            const data = await resp.json();
            allTiers = (data.tiers || []).filter(t => t.type === 'paid' && t.active);
        } catch (e) {
            console.error('Failed to fetch tiers:', e);
            allTiers = [];
        }
    }

    // ── Fetch offers ────────────────────────────────────────────────
    async function fetchOffers() {
        try {
            const resp = await fetch('/ghost/api/admin/offers');
            const data = await resp.json();
            allOffers = data.offers || [];
            renderOffersInSettings();
        } catch (e) {
            console.error('Failed to fetch offers:', e);
            allOffers = [];
        }
    }

    // ── Render offers list inside the general settings page ─────────
    function renderOffersInSettings() {
        const container = document.getElementById('offers-list-container');
        if (!container) return;

        const activeOffers = allOffers.filter(o => o.active);

        if (activeOffers.length === 0) {
            container.innerHTML = '';
            return;
        }

        // Show up to 6 offers in a grid
        const displayed = activeOffers.slice(0, 6);
        let html = '<div class="grid grid-cols-1 gap-4 min-[900px]:grid-cols-3 mt-4">';

        displayed.forEach(offer => {
            const tier = allTiers.find(t => t.id === offer.product_id);
            const tierName = tier ? tier.name : 'Unknown';
            const cadence = offer.interval === 'month' ? 'monthly' : 'yearly';
            let discountLabel = '';
            if (offer.discount_type === 'percent') {
                discountLabel = offer.discount_amount + '% off';
            } else if (offer.discount_type === 'fixed') {
                discountLabel = currencySymbol(offer.currency || 'USD') + centsToDecimal(offer.discount_amount) + ' off';
            } else if (offer.discount_type === 'trial') {
                discountLabel = offer.discount_amount + ' days free';
            }

            html += `
            <div class="group flex h-full cursor-pointer flex-col justify-between gap-4 break-words rounded-sm border border-transparent bg-grey-100 p-5 transition-all hover:border-grey-100 hover:bg-grey-75 hover:shadow-sm dark:bg-grey-950 dark:hover:border-grey-800 min-h-[160px]"
                 data-offer-id="${offer.id}" onclick="window.openOfferModal('${offer.id}')">
                <span class="text-[1.65rem] font-bold leading-tight tracking-tight text-black dark:text-white">${escapeHtml(offer.name)}</span>
                <div class="flex flex-col">
                    <span class="text-sm font-semibold uppercase">${discountLabel}</span>
                    <div class="flex gap-1 text-xs">
                        <span class="font-semibold">${escapeHtml(tierName)}</span>
                        <span class="text-grey-700">${cadence}</span>
                    </div>
                </div>
            </div>`;
        });

        html += '</div>';

        if (allOffers.length > 6) {
            html += `<div class="mt-4 border-t border-t-grey-200 pt-2">
                <span class="text-xs text-grey-700 dark:text-grey-600">${allOffers.length} offers in total</span>
            </div>`;
        }

        container.innerHTML = html;
    }

    function escapeHtml(str) {
        const div = document.createElement('div');
        div.textContent = str || '';
        return div.innerHTML;
    }

    // ── Populate tier-cadence select ─────────────────────────────────
    function populateTierCadenceSelect() {
        const select = document.getElementById('offer-modal-tier-cadence');
        if (!select) return;
        select.innerHTML = '';

        allTiers.forEach(tier => {
            const currency = tier.currency || 'USD';
            // Monthly option
            if (tier.monthly_price != null) {
                const opt = document.createElement('option');
                opt.value = tier.id + '-month-' + currency;
                opt.textContent = tier.name + ' — Monthly (' + currencySymbol(currency) + centsToDecimal(tier.monthly_price) + '/month)';
                select.appendChild(opt);
            }
            // Yearly option
            if (tier.yearly_price != null) {
                const opt = document.createElement('option');
                opt.value = tier.id + '-year-' + currency;
                opt.textContent = tier.name + ' — Yearly (' + currencySymbol(currency) + centsToDecimal(tier.yearly_price) + '/year)';
                select.appendChild(opt);
            }
        });

        // Update currency in amount type select
        updateAmountTypeCurrency();
    }

    function getSelectedTierData() {
        const select = document.getElementById('offer-modal-tier-cadence');
        if (!select || !select.value) return null;
        const parts = select.value.split('-');
        const tierId = parts[0];
        const period = parts[1];
        const currency = parts[2] || 'USD';
        const tier = allTiers.find(t => t.id === tierId);
        return { tierId, period, currency, tier };
    }

    function updateAmountTypeCurrency() {
        const data = getSelectedTierData();
        if (!data) return;
        const amountTypeSelect = document.getElementById('offer-modal-amount-type');
        if (amountTypeSelect && amountTypeSelect.options.length > 1) {
            amountTypeSelect.options[1].textContent = data.currency;
            amountTypeSelect.options[1].value = 'fixed';
        }
    }

    // ── Show/hide sections based on offer type ──────────────────────
    function updateOfferTypeSections() {
        const isDiscount = document.getElementById('offer-type-discount').checked;
        const discountSection = document.getElementById('offer-discount-section');
        const trialSection = document.getElementById('offer-trial-section');
        const durationSection = document.getElementById('offer-duration-section');
        const durationMonthsSection = document.getElementById('offer-duration-months-section');

        if (isDiscount) {
            discountSection.classList.remove('hidden');
            durationSection.classList.remove('hidden');
            trialSection.classList.add('hidden');
            updateDurationVisibility();
        } else {
            discountSection.classList.add('hidden');
            durationSection.classList.add('hidden');
            durationMonthsSection.classList.add('hidden');
            trialSection.classList.remove('hidden');
        }
    }

    function updateDurationVisibility() {
        const duration = document.getElementById('offer-modal-duration').value;
        const monthsSection = document.getElementById('offer-duration-months-section');
        if (duration === 'repeating') {
            monthsSection.classList.remove('hidden');
        } else {
            monthsSection.classList.add('hidden');
        }
    }

    // ── Preview ─────────────────────────────────────────────────────
    function updateOfferPreview() {
        const name = document.getElementById('offer-modal-name').value;
        const displayTitle = document.getElementById('offer-modal-display-title').value;
        const displayDesc = document.getElementById('offer-modal-display-description').value;
        const isDiscount = document.getElementById('offer-type-discount').checked;
        const amount = parseFloat(document.getElementById('offer-modal-amount').value) || 0;
        const amountType = document.getElementById('offer-modal-amount-type').value;
        const trialDays = parseInt(document.getElementById('offer-modal-trial-days').value) || 0;
        const code = document.getElementById('offer-modal-code').value;

        const data = getSelectedTierData();
        const currency = data ? data.currency : 'USD';
        const tier = data ? data.tier : null;
        const period = data ? data.period : 'month';
        const originalPrice = tier ? (period === 'month' ? tier.monthly_price : tier.yearly_price) || 0 : 0;

        // Badge
        const badge = document.getElementById('offer-preview-badge');
        if (isDiscount) {
            if (amountType === 'percent') {
                badge.textContent = amount + '% off';
                badge.className = 'inline-block px-2 py-1 rounded text-xs font-bold uppercase bg-green/10 text-green';
            } else {
                badge.textContent = currencySymbol(currency) + amount + ' off';
                badge.className = 'inline-block px-2 py-1 rounded text-xs font-bold uppercase bg-blue/10 text-blue';
            }
        } else {
            badge.textContent = trialDays + ' days free';
            badge.className = 'inline-block px-2 py-1 rounded text-xs font-bold uppercase bg-pink/10 text-pink';
        }

        // Display title
        document.getElementById('offer-preview-display-title').textContent = displayTitle || name || 'Your offer';

        // Description
        document.getElementById('offer-preview-description').textContent = displayDesc || '';

        // Prices
        let newPrice = originalPrice;
        if (isDiscount) {
            if (amountType === 'percent') {
                newPrice = originalPrice - (originalPrice * amount / 100);
            } else {
                newPrice = originalPrice - (amount * 100);
            }
        }
        if (newPrice < 0) newPrice = 0;

        const sym = currencySymbol(currency);
        document.getElementById('offer-preview-new-price').textContent = sym + centsToDecimal(newPrice);

        if (isDiscount) {
            document.getElementById('offer-preview-original-price').textContent = sym + centsToDecimal(originalPrice);
            document.getElementById('offer-preview-original-price').classList.remove('hidden');
        } else {
            document.getElementById('offer-preview-original-price').classList.add('hidden');
        }

        // Tier/cadence
        const tierName = tier ? tier.name : 'Tier';
        document.getElementById('offer-preview-tier-cadence').textContent = tierName + ' — ' + (period === 'month' ? 'monthly' : 'yearly');

        // Code URL
        const codeUrl = document.getElementById('offer-code-url');
        if (code) {
            codeUrl.textContent = window.location.origin + '/' + code;
        } else {
            codeUrl.textContent = '';
        }
    }

    // ── Open modal ──────────────────────────────────────────────────
    window.openOfferModal = async function(offerId) {
        await fetchTiers();
        populateTierCadenceSelect();

        const modal = document.getElementById('offer-modal');
        if (!modal) return;

        offerModalDirty = false;
        editingOfferId = offerId || null;

        if (editingOfferId) {
            // Editing existing offer
            const offer = allOffers.find(o => o.id === editingOfferId);
            if (!offer) return;

            document.getElementById('offer-modal-title').textContent = 'Edit offer';
            document.getElementById('offer-modal-save').textContent = 'Save';
            document.getElementById('offer-modal-name').value = offer.name || '';
            document.getElementById('offer-modal-display-title').value = offer.portal_title || '';
            document.getElementById('offer-modal-display-description').value = offer.portal_description || '';
            document.getElementById('offer-modal-code').value = offer.code || '';

            // Set type
            if (offer.discount_type === 'trial') {
                document.getElementById('offer-type-trial').checked = true;
                document.getElementById('offer-modal-trial-days').value = offer.discount_amount || 7;
            } else {
                document.getElementById('offer-type-discount').checked = true;
                document.getElementById('offer-modal-amount-type').value = offer.discount_type === 'fixed' ? 'fixed' : 'percent';
                if (offer.discount_type === 'fixed') {
                    document.getElementById('offer-modal-amount').value = centsToDecimal(offer.discount_amount);
                } else {
                    document.getElementById('offer-modal-amount').value = offer.discount_amount;
                }
            }

            // Set tier-cadence
            const tierCadenceValue = offer.product_id + '-' + offer.interval + '-' + (offer.currency || 'USD');
            const select = document.getElementById('offer-modal-tier-cadence');
            for (let i = 0; i < select.options.length; i++) {
                if (select.options[i].value === tierCadenceValue) {
                    select.selectedIndex = i;
                    break;
                }
            }

            // Duration
            document.getElementById('offer-modal-duration').value = offer.duration || 'once';
            if (offer.duration_in_months) {
                document.getElementById('offer-modal-duration-months').value = offer.duration_in_months;
            }

            // Show archive button for editing
            const archiveContainer = document.getElementById('offer-archive-container');
            archiveContainer.classList.remove('hidden');
            const archiveBtn = document.getElementById('offer-modal-archive');
            archiveBtn.textContent = offer.active ? 'Archive offer' : 'Reactivate offer';

        } else {
            // New offer
            document.getElementById('offer-modal-title').textContent = 'New offer';
            document.getElementById('offer-modal-save').textContent = 'Save & publish';
            document.getElementById('offer-modal-name').value = '';
            document.getElementById('offer-modal-display-title').value = '';
            document.getElementById('offer-modal-display-description').value = '';
            document.getElementById('offer-modal-code').value = '';
            document.getElementById('offer-modal-amount').value = '';
            document.getElementById('offer-modal-trial-days').value = '7';
            document.getElementById('offer-modal-duration').value = 'once';
            document.getElementById('offer-modal-duration-months').value = '3';
            document.getElementById('offer-type-discount').checked = true;
            document.getElementById('offer-modal-amount-type').value = 'percent';
            document.getElementById('offer-archive-container').classList.add('hidden');
        }

        updateOfferTypeSections();
        updateAmountTypeCurrency();
        updateOfferPreview();
        updateNameCount();

        modal.classList.remove('hidden');
        document.body.style.overflow = 'hidden';
    };

    // ── Close modal ─────────────────────────────────────────────────
    function closeOfferModal() {
        if (offerModalDirty) {
            if (window.showUnsavedChangesModal) {
                window.showUnsavedChangesModal(() => {
                    offerModalDirty = false;
                    actuallyCloseOfferModal();
                });
                return;
            } else if (!confirm('You have unsaved changes. Are you sure you want to leave?')) {
                return;
            }
        }
        actuallyCloseOfferModal();
    }

    function actuallyCloseOfferModal() {
        const modal = document.getElementById('offer-modal');
        if (modal) {
            modal.classList.add('hidden');
            document.body.style.overflow = '';
            offerModalDirty = false;
            editingOfferId = null;
        }
    }

    window.closeOfferModal = closeOfferModal;
    window.actuallyCloseOfferModal = actuallyCloseOfferModal;

    // ── Save offer ──────────────────────────────────────────────────
    async function saveOffer() {
        const name = document.getElementById('offer-modal-name').value.trim();
        const code = document.getElementById('offer-modal-code').value.trim();
        const displayTitle = document.getElementById('offer-modal-display-title').value.trim();
        const displayDesc = document.getElementById('offer-modal-display-description').value.trim();

        if (!name) {
            alert('Offer name is required.');
            return;
        }
        if (!code) {
            alert('Offer code is required.');
            return;
        }

        const data = getSelectedTierData();
        if (!data) {
            alert('Please select a tier.');
            return;
        }

        const isDiscount = document.getElementById('offer-type-discount').checked;
        let discountType, discountAmount;

        if (isDiscount) {
            const amountType = document.getElementById('offer-modal-amount-type').value;
            const amount = parseFloat(document.getElementById('offer-modal-amount').value) || 0;

            if (amount <= 0) {
                alert('Enter an amount greater than 0.');
                return;
            }

            if (amountType === 'percent') {
                discountType = 'percent';
                discountAmount = amount;
                if (discountAmount < 0 || discountAmount > 100) {
                    alert('Percentage must be between 0 and 100.');
                    return;
                }
            } else {
                discountType = 'fixed';
                discountAmount = Math.round(amount * 100);
            }
        } else {
            discountType = 'trial';
            discountAmount = parseInt(document.getElementById('offer-modal-trial-days').value) || 0;
            if (discountAmount < 1) {
                alert('Free trial must be at least 1 day.');
                return;
            }
        }

        const duration = isDiscount ? document.getElementById('offer-modal-duration').value : 'trial';
        const durationInMonths = duration === 'repeating' ? parseInt(document.getElementById('offer-modal-duration-months').value) || 0 : null;

        const payload = {
            offers: [{
                name: name,
                code: code,
                product_id: data.tierId,
                discount_type: discountType,
                discount_amount: discountAmount,
                interval: data.period,
                duration: duration,
                duration_in_months: durationInMonths,
                currency: data.currency,
                portal_title: displayTitle,
                portal_description: displayDesc,
                active: true
            }]
        };

        const saveBtn = document.getElementById('offer-modal-save');
        saveBtn.textContent = 'Saving...';
        saveBtn.disabled = true;

        try {
            let resp;
            if (editingOfferId) {
                resp = await fetch('/ghost/api/admin/offers/' + editingOfferId, {
                    method: 'PUT',
                    headers: { 'Content-Type': 'application/json' },
                    body: JSON.stringify(payload)
                });
            } else {
                resp = await fetch('/ghost/api/admin/offers', {
                    method: 'POST',
                    headers: { 'Content-Type': 'application/json' },
                    body: JSON.stringify(payload)
                });
            }

            if (resp.ok) {
                offerModalDirty = false;
                actuallyCloseOfferModal();
                fetchOffers();
            } else {
                const err = await resp.json();
                alert('Error saving offer: ' + ((err.errors && err.errors[0] && err.errors[0].message) || 'Unknown error'));
            }
        } catch (e) {
            alert('Network error: ' + e.message);
        } finally {
            saveBtn.textContent = editingOfferId ? 'Save' : 'Save & publish';
            saveBtn.disabled = false;
        }
    }

    // ── Archive/reactivate offer ────────────────────────────────────
    async function toggleOfferArchive() {
        if (!editingOfferId) return;
        const offer = allOffers.find(o => o.id === editingOfferId);
        if (!offer) return;

        const newActive = !offer.active;
        const action = newActive ? 'reactivate' : 'archive';
        if (!confirm(`Are you sure you want to ${action} "${offer.name}"?`)) return;

        try {
            const resp = await fetch('/ghost/api/admin/offers/' + editingOfferId, {
                method: 'PUT',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({
                    offers: [{
                        name: offer.name,
                        code: offer.code,
                        product_id: offer.product_id,
                        discount_type: offer.discount_type,
                        discount_amount: offer.discount_amount,
                        interval: offer.interval,
                        duration: offer.duration,
                        active: newActive
                    }]
                })
            });

            if (resp.ok) {
                offerModalDirty = false;
                actuallyCloseOfferModal();
                fetchOffers();
            } else {
                alert('Failed to ' + action + ' offer.');
            }
        } catch (e) {
            alert('Network error: ' + e.message);
        }
    }

    // ── Name count ──────────────────────────────────────────────────
    function updateNameCount() {
        const nameInput = document.getElementById('offer-modal-name');
        const counter = document.getElementById('offer-name-count');
        if (!nameInput || !counter) return;
        const len = nameInput.value.length;
        counter.textContent = len;
        counter.className = len > 40 ? 'text-red font-bold' : 'text-green font-bold';
    }

    // ── Auto-generate code from name ────────────────────────────────
    let codeManuallyEdited = false;

    function autoGenerateCode() {
        if (codeManuallyEdited && editingOfferId) return;
        const name = document.getElementById('offer-modal-name').value;
        const codeInput = document.getElementById('offer-modal-code');
        if (!codeManuallyEdited) {
            codeInput.value = slugify(name);
        }
    }

    // ── Auto-generate display title from name ───────────────────────
    let displayTitleManuallyEdited = false;

    function autoGenerateDisplayTitle() {
        if (displayTitleManuallyEdited && editingOfferId) return;
        const name = document.getElementById('offer-modal-name').value;
        const displayTitleInput = document.getElementById('offer-modal-display-title');
        if (!displayTitleManuallyEdited) {
            displayTitleInput.value = name;
        }
    }

    // ── Update the "Add offer" / "Manage offers" button text ────────
    function updateOfferButton() {
        const btn = document.getElementById('offers-add-button');
        if (!btn) return;
        if (allOffers.length > 0) {
            btn.querySelector('span').textContent = 'Manage offers';
        } else {
            btn.querySelector('span').textContent = 'Add offer';
        }
    }

    // ── Wire up events ──────────────────────────────────────────────
    function initOffers() {
        // Close button
        const closeBtn = document.getElementById('offer-modal-close');
        if (closeBtn) closeBtn.onclick = closeOfferModal;

        // Overlay click
        const overlay = document.getElementById('offer-modal-overlay');
        if (overlay) overlay.onclick = closeOfferModal;

        // Save
        const saveBtn = document.getElementById('offer-modal-save');
        if (saveBtn) saveBtn.onclick = saveOffer;

        // Archive
        const archiveBtn = document.getElementById('offer-modal-archive');
        if (archiveBtn) archiveBtn.onclick = toggleOfferArchive;

        // Type change
        const typeDiscount = document.getElementById('offer-type-discount');
        const typeTrial = document.getElementById('offer-type-trial');
        if (typeDiscount) typeDiscount.onchange = function() { offerModalDirty = true; updateOfferTypeSections(); updateOfferPreview(); };
        if (typeTrial) typeTrial.onchange = function() { offerModalDirty = true; updateOfferTypeSections(); updateOfferPreview(); };

        // Duration change
        const durationSelect = document.getElementById('offer-modal-duration');
        if (durationSelect) durationSelect.onchange = function() { offerModalDirty = true; updateDurationVisibility(); };

        // Tier-cadence change
        const tierCadence = document.getElementById('offer-modal-tier-cadence');
        if (tierCadence) tierCadence.onchange = function() { offerModalDirty = true; updateAmountTypeCurrency(); updateOfferPreview(); };

        // Amount type change
        const amountType = document.getElementById('offer-modal-amount-type');
        if (amountType) amountType.onchange = function() { offerModalDirty = true; updateOfferPreview(); };

        // Name input
        const nameInput = document.getElementById('offer-modal-name');
        if (nameInput) nameInput.oninput = function() {
            offerModalDirty = true;
            updateNameCount();
            autoGenerateCode();
            autoGenerateDisplayTitle();
            updateOfferPreview();
        };

        // Display title
        const displayTitleInput = document.getElementById('offer-modal-display-title');
        if (displayTitleInput) displayTitleInput.oninput = function() {
            offerModalDirty = true;
            displayTitleManuallyEdited = true;
            updateOfferPreview();
        };

        // Display description
        const displayDescInput = document.getElementById('offer-modal-display-description');
        if (displayDescInput) displayDescInput.oninput = function() { offerModalDirty = true; updateOfferPreview(); };

        // Code input
        const codeInput = document.getElementById('offer-modal-code');
        if (codeInput) codeInput.oninput = function() {
            offerModalDirty = true;
            codeManuallyEdited = true;
            updateOfferPreview();
        };

        // Amount
        const amountInput = document.getElementById('offer-modal-amount');
        if (amountInput) amountInput.oninput = function() { offerModalDirty = true; updateOfferPreview(); };

        // Trial days
        const trialInput = document.getElementById('offer-modal-trial-days');
        if (trialInput) trialInput.oninput = function() { offerModalDirty = true; updateOfferPreview(); };

        // Duration months
        const durationMonthsInput = document.getElementById('offer-modal-duration-months');
        if (durationMonthsInput) durationMonthsInput.oninput = function() { offerModalDirty = true; };

        // "Add offer" button in settings
        const addBtn = document.getElementById('offers-add-button');
        if (addBtn) addBtn.onclick = function() { window.openOfferModal(null); };

        // onbeforeunload
        window.onbeforeunload = function(e) {
            if (offerModalDirty) {
                // Return string for legacy, preventDefault for modern
                return 'You have unsaved changes. Are you sure you want to leave?';
            }
        };

        // HTMX swap listener - ensure it's only added once
        if (!window._offersHtmxListenerAdded) {
            document.addEventListener('htmx:afterSwap', function() {
                // If the offers list container is in the DOM, fetch them and re-bind events
                if (document.getElementById('offers-list-container')) {
                    initOffers();
                }
            });
            window._offersHtmxListenerAdded = true;
        }

        // Initial load
        fetchOffers();
    }

    window.initOffers = initOffers;

    // Init on DOMContentLoaded or immediately
    if (document.readyState === 'loading') {
        document.addEventListener('DOMContentLoaded', initOffers);
    } else {
        initOffers();
    }
})();
