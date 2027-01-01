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

/// Built-in preset smart rules (b1–b10) with stable IDs and priorities.
pub fn builtin_smart_rules() -> Vec<SmartRule> {
    let presets: &[(&str, &str, &str, &str, i32)] = &[
        (
            "b1",
            "swiggy instamart",
            "Groceries",
            "Swiggy Instamart",
            20,
        ),
        ("b2", "swiggy", "Food", "Swiggy", 10),
        ("b3", "zomato", "Food", "Zomato", 10),
        ("b4", "blinkit", "Groceries", "Blinkit", 10),
        ("b5", "zepto", "Groceries", "Zepto", 10),
        ("b6", "uber", "Transport", "Uber", 10),
        ("b7", "ola", "Transport", "Ola", 10),
        ("b8", "netflix", "Subscriptions", "Netflix", 10),
        ("b9", "spotify", "Subscriptions", "Spotify", 10),
        ("b10", "amazon", "Shopping", "Amazon", 10),
    ];
    presets
        .iter()
        .map(|(id, text, cat, norm, priority)| SmartRule {
            id: (*id).into(),
            condition: RuleCondition::Contains {
                text: (*text).into(),
            },
            category: Some((*cat).into()),
            normalized_merchant: Some((*norm).into()),
            priority: *priority,
        })
        .collect()
}

pub const MAX_USER_CONDITIONS: usize = 10;
pub const MAX_USER_ACTIONS: usize = 5;
pub const MAX_RULE_TEXT_LEN: usize = 120;
pub const MAX_ACTION_TEXT_LEN: usize = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum RuleConnector {
    And,
    Or,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum RuleField {
    Merchant,
    AmountPaise,
    IsIncome,
    PaymentMethod,
    Sender,
    Note,
    Category,
    Bank,
    Mask,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum RuleOp {
    Eq,
    Neq,
    Contains,
    StartsWith,
    Gt,
    Gte,
    Lt,
    Lte,
    Between,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum RuleValue {
    Paise { value: i64 },
    Bool { value: bool },
    Text { value: String },
    Between { min_paise: i64, max_paise: i64 },
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct UserCondition {
    pub field: RuleField,
    pub op: RuleOp,
    pub value: RuleValue,
    pub connector: Option<RuleConnector>,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum UserAction {
    SetCategory { category: String },
    RenameMerchant { name: String },
    BlockSave,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct UserRule {
    pub id: String,
    pub priority: i32,
    pub created_at_ms: i64,
    pub enabled: bool,
    pub conditions: Vec<UserCondition>,
    pub actions: Vec<UserAction>,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RuleTx {
    pub merchant: String,
    pub amount_paise: i64,
    pub is_income: bool,
    pub payment_method: String,
    pub sender: String,
    pub note: Option<String>,
    pub category: String,
    pub bank: Option<String>,
    pub mask: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct UserRuleMatch {
    pub rule_id: String,
    pub actions: Vec<UserAction>,
}

fn valid_text(s: &str, max_len: usize) -> bool {
    let t = s.trim();
    !t.is_empty() && t.chars().count() <= max_len
}

fn condition_valid(c: &UserCondition) -> bool {
    match (c.field, c.op, &c.value) {
        (RuleField::Bank, RuleOp::Eq, RuleValue::Text { value }) => {
            value.trim().chars().count() <= MAX_RULE_TEXT_LEN
        }
        (
            RuleField::Merchant
            | RuleField::PaymentMethod
            | RuleField::Sender
            | RuleField::Note
            | RuleField::Category
            | RuleField::Bank
            | RuleField::Mask,
            RuleOp::Eq | RuleOp::Neq | RuleOp::Contains | RuleOp::StartsWith,
            RuleValue::Text { value },
        ) => valid_text(value, MAX_RULE_TEXT_LEN),
        (
            RuleField::AmountPaise,
            RuleOp::Eq | RuleOp::Neq | RuleOp::Gt | RuleOp::Gte | RuleOp::Lt | RuleOp::Lte,
            RuleValue::Paise { value },
        ) => *value >= 0,
        (
            RuleField::AmountPaise,
            RuleOp::Between,
            RuleValue::Between {
                min_paise,
                max_paise,
            },
        ) => *min_paise >= 0 && *max_paise >= 0 && *min_paise <= *max_paise,
        (RuleField::IsIncome, RuleOp::Eq | RuleOp::Neq, RuleValue::Bool { .. }) => true,
        _ => false,
    }
}

fn action_valid(a: &UserAction) -> bool {
    match a {
        UserAction::SetCategory { category } => valid_text(category, MAX_ACTION_TEXT_LEN),
        UserAction::RenameMerchant { name } => valid_text(name, MAX_ACTION_TEXT_LEN),
        UserAction::BlockSave => true,
    }
}

fn rule_valid(r: &UserRule) -> bool {
    r.enabled
        && !r.id.trim().is_empty()
        && (1..=MAX_USER_CONDITIONS).contains(&r.conditions.len())
        && (1..=MAX_USER_ACTIONS).contains(&r.actions.len())
        && r.conditions.iter().all(condition_valid)
        && r.actions.iter().all(action_valid)
}

fn eval_text(actual: &str, op: RuleOp, needle: &str) -> bool {
    let a = actual.trim().to_ascii_lowercase();
    let n = needle.trim().to_ascii_lowercase();
    match op {
        RuleOp::Eq => a == n,
        RuleOp::Neq => a != n,
        RuleOp::Contains => a.contains(&n),
        RuleOp::StartsWith => a.starts_with(&n),
        _ => false,
    }
}

fn eval_condition(c: &UserCondition, tx: &RuleTx) -> bool {
    match (c.field, &c.value) {
        (RuleField::Merchant, RuleValue::Text { value }) => eval_text(&tx.merchant, c.op, value),
        (RuleField::PaymentMethod, RuleValue::Text { value }) => {
            eval_text(&tx.payment_method, c.op, value)
        }
        (RuleField::Sender, RuleValue::Text { value }) => eval_text(&tx.sender, c.op, value),
        (RuleField::Note, RuleValue::Text { value }) => {
            eval_text(tx.note.as_deref().unwrap_or(""), c.op, value)
        }
        (RuleField::Category, RuleValue::Text { value }) => eval_text(&tx.category, c.op, value),
        (RuleField::Bank, RuleValue::Text { value }) if c.op == RuleOp::Eq => {
            eval_text(tx.bank.as_deref().unwrap_or(""), c.op, value)
        }
        (RuleField::Bank, RuleValue::Text { value }) => tx
            .bank
            .as_deref()
            .is_some_and(|b| eval_text(b, c.op, value)),
        (RuleField::Mask, RuleValue::Text { value }) => tx
            .mask
            .as_deref()
            .is_some_and(|m| eval_text(m, c.op, value)),
        (RuleField::AmountPaise, RuleValue::Paise { value }) => match c.op {
            RuleOp::Eq => tx.amount_paise == *value,
            RuleOp::Neq => tx.amount_paise != *value,
            RuleOp::Gt => tx.amount_paise > *value,
            RuleOp::Gte => tx.amount_paise >= *value,
            RuleOp::Lt => tx.amount_paise < *value,
            RuleOp::Lte => tx.amount_paise <= *value,
            _ => false,
        },
        (
            RuleField::AmountPaise,
            RuleValue::Between {
                min_paise,
                max_paise,
            },
        ) => {
            c.op == RuleOp::Between
                && tx.amount_paise >= *min_paise
                && tx.amount_paise <= *max_paise
        }
        (RuleField::IsIncome, RuleValue::Bool { value }) => match c.op {
            RuleOp::Eq => tx.is_income == *value,
            RuleOp::Neq => tx.is_income != *value,
            _ => false,
        },
        _ => false,
    }
}

/// Evaluates user rules in deterministic order:
/// `priority` ASC -> `created_at_ms` DESC -> `id` ASC.
/// Left-folds conditions with `AND`/`OR`. Malformed or disabled rules are skipped.
pub fn evaluate_user_rules(rules: &[UserRule], tx: &RuleTx) -> Option<UserRuleMatch> {
    let mut candidates: Vec<&UserRule> = rules.iter().filter(|r| rule_valid(r)).collect();
    candidates.sort_by(|a, b| {
        a.priority
            .cmp(&b.priority)
            .then_with(|| b.created_at_ms.cmp(&a.created_at_ms))
            .then_with(|| a.id.cmp(&b.id))
    });

    for rule in candidates {
        let mut iter = rule.conditions.iter();
        let Some(first) = iter.next() else { continue };
        let mut acc = eval_condition(first, tx);
        for cond in iter {
            let matched = eval_condition(cond, tx);
            acc = match cond.connector.unwrap_or(RuleConnector::And) {
                RuleConnector::And => acc && matched,
                RuleConnector::Or => acc || matched,
            };
        }
        if acc {
            return Some(UserRuleMatch {
                rule_id: rule.id.clone(),
                actions: rule.actions.clone(),
            });
        }
    }
    None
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
