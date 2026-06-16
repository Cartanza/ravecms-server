-- Increase size of product description to support long Printify/POD descriptions
ALTER TABLE cartanza_products MODIFY COLUMN description TEXT NULL;
