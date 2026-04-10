-- Add homepage_type and homepage_page_slug settings
INSERT IGNORE INTO settings (id, `group`, `key`, value, type, flags, created_at, created_by)
VALUES (
    '67e1a0000000000000000001',
    'site',
    'homepage_type',
    'posts',
    'string',
    NULL,
    NOW(),
    '1'
);

INSERT IGNORE INTO settings (id, `group`, `key`, value, type, flags, created_at, created_by)
VALUES (
    '67e1a0000000000000000002',
    'site',
    'homepage_page_slug',
    NULL,
    'string',
    NULL,
    NOW(),
    '1'
);

INSERT IGNORE INTO settings (id, `group`, `key`, value, `type`, flags, created_at, created_by)
VALUES(
    '67e1a0000000000000000003', 
    'commerce', 
    'commerce_enabled', 
    'true', 
    'boolean', 
    NULL, 
    NOW(), 
    '1'
);
