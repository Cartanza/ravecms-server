-- Track POD provider origin on products
ALTER TABLE cartanza_products
    ADD COLUMN pod_provider VARCHAR(32) NULL AFTER event,
    ADD COLUMN pod_external_product_id VARCHAR(64) NULL AFTER pod_provider,
    ADD COLUMN pod_blueprint_id INT NULL AFTER pod_external_product_id,
    ADD COLUMN pod_print_provider_id INT NULL AFTER pod_blueprint_id,
    ADD COLUMN pod_synced_at DATETIME NULL AFTER pod_print_provider_id,
    ADD UNIQUE INDEX idx_pod_external_product (pod_provider, pod_external_product_id);

-- Track POD variant IDs on variants
ALTER TABLE cartanza_variants
    ADD COLUMN pod_external_variant_id VARCHAR(64) NULL AFTER download_url,
    ADD INDEX idx_pod_external_variant_id (pod_external_variant_id);

-- Track POD order linkage
ALTER TABLE cartanza_orders
    ADD COLUMN pod_provider VARCHAR(32) NULL AFTER rsvp_status,
    ADD COLUMN pod_external_order_id VARCHAR(64) NULL AFTER pod_provider,
    ADD COLUMN pod_status VARCHAR(32) NULL AFTER pod_external_order_id,
    ADD COLUMN pod_sent_at DATETIME NULL AFTER pod_status,
    ADD INDEX idx_pod_external_order (pod_provider, pod_external_order_id);

-- Track per-item fulfillment (works for any provider)
ALTER TABLE cartanza_order_items
    ADD COLUMN pod_line_item_status VARCHAR(32) NULL AFTER digital,
    ADD COLUMN pod_tracking_carrier VARCHAR(64) NULL AFTER pod_line_item_status,
    ADD COLUMN pod_tracking_number VARCHAR(128) NULL AFTER pod_tracking_carrier,
    ADD COLUMN pod_tracking_url VARCHAR(512) NULL AFTER pod_tracking_number;
