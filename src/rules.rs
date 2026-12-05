//! Smart Rules Engine: condition -> action rules for auto-categorization
//! and merchant normalization.

/// Condition to match against a merchant name (case-insensitive).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum RuleCondition {
    Contains { text: String },
    StartsWith { prefix: String },
    Exact { text: String },
}

/// A user-defined or preset smart rule.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SmartRule {
    pub id: String,
    pub condition: RuleCondition,
    pub category: Option<String>,
    pub normalized_merchant: Option<String>,
    pub priority: i32,
}

/// Result of applying the highest-priority matching smart rule.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RuleMatch {
    pub rule_id: String,
    pub category: Option<String>,
    pub normalized_merchant: Option<String>,
}

impl RuleCondition {
    fn matches(&self, merchant_lower: &str) -> bool {
        match self {
            RuleCondition::Contains { text } => {
                let needle = text.trim().to_ascii_lowercase();
                !needle.is_empty() && merchant_lower.contains(&needle)
            }
            RuleCondition::StartsWith { prefix } => {
                let needle = prefix.trim().to_ascii_lowercase();
                !needle.is_empty() && merchant_lower.starts_with(&needle)
            }
            RuleCondition::Exact { text } => {
                let needle = text.trim().to_ascii_lowercase();
                !needle.is_empty() && merchant_lower == needle
            }
        }
    }
}

/// Evaluates `rules` against `merchant` and returns the highest-priority match.
/// Ties are broken by first occurrence in `rules`.
pub fn apply_smart_rules(merchant: &str, rules: &[SmartRule]) -> Option<RuleMatch> {
    let m = merchant.trim().to_ascii_lowercase();
    if m.is_empty() {
        return None;
    }

    let mut best: Option<&SmartRule> = None;
    for rule in rules {
        if rule.condition.matches(&m) {
            match best {
                None => best = Some(rule),
                Some(curr) if rule.priority > curr.priority => best = Some(rule),
                _ => {}
            }
        }
    }

    best.map(|r| RuleMatch {
        rule_id: r.id.clone(),
        category: r.category.clone(),
        normalized_merchant: r.normalized_merchant.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_highest_priority_rule() {
        let rules = vec![
            SmartRule {
                id: "r1".into(),
                condition: RuleCondition::Contains {
                    text: "swiggy".into(),
                },
                category: Some("Food".into()),
                normalized_merchant: Some("Swiggy".into()),
                priority: 1,
            },
            SmartRule {
                id: "r2".into(),
                condition: RuleCondition::StartsWith {
                    prefix: "swiggy instamart".into(),
                },
                category: Some("Groceries".into()),
                normalized_merchant: Some("Swiggy Instamart".into()),
                priority: 10,
            },
        ];

        let m = apply_smart_rules("SWIGGY INSTAMART BLR", &rules).unwrap();
        assert_eq!(m.rule_id, "r2");
        assert_eq!(m.category.as_deref(), Some("Groceries"));
        assert_eq!(m.normalized_merchant.as_deref(), Some("Swiggy Instamart"));
    }

    #[test]
    fn exact_match_and_empty_inputs() {
        let rules = vec![SmartRule {
            id: "r_exact".into(),
            condition: RuleCondition::Exact {
                text: "netflix".into(),
            },
            category: Some("Subscriptions".into()),
            normalized_merchant: Some("Netflix".into()),
            priority: 5,
        }];

        assert!(apply_smart_rules("Netflix", &rules).is_some());
        assert!(apply_smart_rules("Netflix India", &rules).is_none());
        assert!(apply_smart_rules("", &rules).is_none());
    }
}
