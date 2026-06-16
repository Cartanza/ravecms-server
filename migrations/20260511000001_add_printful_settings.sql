INSERT INTO settings (id, `group`, `key`, value, type, flags, created_at, created_by) VALUES 
('663f6f000000000000000001', 'printful', 'printful_api_token', '', 'string', 'RO', NOW(), '1'),
('663f6f000000000000000002', 'printful', 'printful_shop_id', '', 'string', 'RO', NOW(), '1'),
('663f6f000000000000000003', 'printful', 'printful_webhook_secret', '', 'string', 'RO', NOW(), '1'),
('663f6f000000000000000004', 'printful', 'printful_auto_fulfill', 'false', 'boolean', 'RO', NOW(), '1')
ON DUPLICATE KEY UPDATE `group` = VALUES(`group`), type = VALUES(type), flags = VALUES(flags);
