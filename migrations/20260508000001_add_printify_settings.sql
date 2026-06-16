INSERT INTO settings (id, `group`, `key`, value, type, flags, created_at, created_by) VALUES 
('663b6f000000000000000001', 'printify', 'printify_api_token', '', 'string', 'RO', NOW(), '1'),
('663b6f000000000000000002', 'printify', 'printify_shop_id', '', 'string', 'RO', NOW(), '1'),
('663b6f000000000000000003', 'printify', 'printify_webhook_secret', '', 'string', 'RO', NOW(), '1'),
('663b6f000000000000000004', 'printify', 'printify_auto_fulfill', 'false', 'boolean', 'RO', NOW(), '1')
ON DUPLICATE KEY UPDATE `group` = VALUES(`group`), type = VALUES(type), flags = VALUES(flags);
