use crate::models::{Member, PostEntry};
use sqlx::MySqlPool;
use std::collections::{HashSet, HashMap};

pub struct ContentAccessService {
    db: MySqlPool,
}

impl ContentAccessService {
    pub fn new(db: MySqlPool) -> Self {
        Self { db }
    }

    /// Checks if a member has access to a post based on its visibility and associated products.
    pub async fn check_access(&self, post_id: &str, visibility: &str, member: Option<&Member>) -> bool {
        // 1. Public is always accessible
        if visibility == "public" {
            return true;
        }

        // 2. All others require a member
        let Some(m) = member else { return false; };

        // 3. Status-based checks
        match visibility {
            "members" => true,
            "paid" => m.status == "paid" || m.status == "comped",
            "tiers" => {
                // Get products associated with the post
                let post_products = sqlx::query!(
                    "SELECT product_id FROM posts_products WHERE post_id = ?",
                    post_id
                )
                .fetch_all(&self.db)
                .await
                .unwrap_or_default();
                
                if post_products.is_empty() {
                    // Ghost behavior: If visibility is "tiers" but no tiers are selected, 
                    // it behaves like "members".
                    return true;
                }
                
                // Get products associated with the member
                let member_products = sqlx::query!(
                    "SELECT product_id FROM members_products WHERE member_id = ?",
                    m.id
                )
                .fetch_all(&self.db)
                .await
                .unwrap_or_default();
                
                let member_prod_ids: HashSet<String> = member_products
                    .into_iter()
                    .map(|p| p.product_id)
                    .collect();
                
                post_products.into_iter().any(|p| member_prod_ids.contains(&p.product_id))
            }
            _ => {
                // Check if any specific product restriction exists (legacy/custom behavior)
                let post_products = sqlx::query!(
                    "SELECT product_id FROM posts_products WHERE post_id = ?",
                    post_id
                )
                .fetch_all(&self.db)
                .await
                .unwrap_or_default();
                
                if post_products.is_empty() {
                    return true;
                }
                
                let member_products = sqlx::query!(
                    "SELECT product_id FROM members_products WHERE member_id = ?",
                    m.id
                )
                .fetch_all(&self.db)
                .await
                .unwrap_or_default();
                
                let member_prod_ids: HashSet<String> = member_products
                    .into_iter()
                    .map(|p| p.product_id)
                    .collect();
                
                post_products.into_iter().any(|p| member_prod_ids.contains(&p.product_id))
            }
        }
    }

    /// Checks access for multiple posts at once efficiently.
    pub async fn check_access_batch(&self, posts: &mut [PostEntry], member: Option<&Member>) {
        if posts.is_empty() {
            return;
        }

        let is_logged_in = member.is_some();
        let is_paid = member.map(|m| m.status == "paid" || m.status == "comped").unwrap_or(false);
        let member_id = member.map(|m| &m.id);

        // 1. Get member's products
        let member_prod_ids: HashSet<String> = if let Some(mid) = member_id {
            sqlx::query!("SELECT product_id FROM members_products WHERE member_id = ?", mid)
                .fetch_all(&self.db)
                .await
                .unwrap_or_default()
                .into_iter()
                .map(|p| p.product_id)
                .collect()
        } else {
            HashSet::new()
        };

        // 2. Identify Tiered posts and batch fetch their products
        let post_ids: Vec<String> = posts.iter().map(|p| p.id.clone()).collect();
        
        let mut post_to_products: HashMap<String, Vec<String>> = HashMap::new();
        for pid in post_ids {
             let prods = sqlx::query!("SELECT product_id FROM posts_products WHERE post_id = ?", pid)
                .fetch_all(&self.db)
                .await
                .unwrap_or_default()
                .into_iter()
                .map(|r| r.product_id)
                .collect::<Vec<String>>();
             if !prods.is_empty() {
                 post_to_products.insert(pid, prods);
             }
        }

        // 3. Update access for each post
        for post in posts.iter_mut() {
            if post.visibility == "public" {
                post.access = true;
                continue;
            }

            if !is_logged_in {
                post.access = false;
                continue;
            }

            post.access = match post.visibility.as_str() {
                "members" => true,
                "paid" => is_paid,
                "tiers" => {
                    match post_to_products.get(&post.id) {
                        Some(post_prods) if !post_prods.is_empty() => {
                            post_prods.iter().any(|pp| member_prod_ids.contains(pp))
                        }
                        _ => true, // default to true (members) if no products
                    }
                }
                _ => {
                    // Fallback to post_products check
                    match post_to_products.get(&post.id) {
                        Some(post_prods) => post_prods.iter().any(|pp| member_prod_ids.contains(pp)),
                        None => true,
                    }
                }
            };
        }
    }
}
