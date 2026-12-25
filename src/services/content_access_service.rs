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

        // Fast path for anonymous visitors: 0 DB queries
        let Some(member) = member else {
            for post in posts.iter_mut() {
                post.access = post.visibility == "public";
            }
            return;
        };

        let is_paid = member.status == "paid" || member.status == "comped";

        // Only query members_products / posts_products if at least one post uses tier-level visibility
        let tiered_post_ids: Vec<&str> = posts
            .iter()
            .filter(|p| !matches!(p.visibility.as_str(), "public" | "members" | "paid"))
            .map(|p| p.id.as_str())
            .collect();

        let (member_prod_ids, post_to_products): (HashSet<String>, HashMap<String, Vec<String>>) =
            if tiered_post_ids.is_empty() {
                (HashSet::new(), HashMap::new())
            } else {
                let member_fut = async {
                    sqlx::query!("SELECT product_id FROM members_products WHERE member_id = ?", member.id)
                        .fetch_all(&self.db)
                        .await
                        .unwrap_or_default()
                        .into_iter()
                        .map(|p| p.product_id)
                        .collect::<HashSet<String>>()
                };

                let posts_fut = async {
                    let placeholders = vec!["?"; tiered_post_ids.len()].join(", ");
                    let query = format!(
                        "SELECT post_id, product_id FROM posts_products WHERE post_id IN ({})",
                        placeholders
                    );
                    let mut q = sqlx::query_as::<_, (String, String)>(&query);
                    for pid in &tiered_post_ids {
                        q = q.bind(*pid);
                    }
                    let rows = q.fetch_all(&self.db).await.unwrap_or_default();
                    let mut map: HashMap<String, Vec<String>> = HashMap::new();
                    for (post_id, product_id) in rows {
                        map.entry(post_id).or_default().push(product_id);
                    }
                    map
                };

                tokio::join!(member_fut, posts_fut)
            };

        // Update access for each post
        for post in posts.iter_mut() {
            post.access = match post.visibility.as_str() {
                "public" | "members" => true,
                "paid" => is_paid,
                _ => match post_to_products.get(&post.id) {
                    Some(post_prods) if !post_prods.is_empty() => {
                        post_prods.iter().any(|pp| member_prod_ids.contains(pp))
                    }
                    _ => true,
                },
            };
        }
    }
}
