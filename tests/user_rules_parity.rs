use kharcha_core::rules::{
    MAX_ACTION_TEXT_LEN, MAX_RULE_TEXT_LEN, MAX_USER_ACTIONS, MAX_USER_CONDITIONS, RuleConnector,
    RuleField, RuleOp, RuleTx, RuleValue, UserAction, UserCondition, UserRule, builtin_smart_rules,
    evaluate_user_rules,
};

fn base_tx() -> RuleTx {
    RuleTx {
        merchant: "  Swiggy Instamart  ".into(),
        amount_paise: 45_000,
        is_income: false,
        payment_method: "UPI".into(),
        sender: "AD-HDFCBK-S".into(),
        note: Some("Lunch order".into()),
        category: "Food & Dining".into(),
        bank: Some("  HDFC Bank  ".into()),
        mask: Some("XX1234".into()),
    }
}

fn cond(field: RuleField, op: RuleOp, value: RuleValue) -> UserCondition {
    UserCondition {
        field,
        op,
        value,
        connector: None,
    }
}

fn cond_with(
    field: RuleField,
    op: RuleOp,
    value: RuleValue,
    connector: RuleConnector,
) -> UserCondition {
    UserCondition {
        field,
        op,
        value,
        connector: Some(connector),
    }
}

fn rule(id: &str, priority: i32, created_at_ms: i64, conditions: Vec<UserCondition>) -> UserRule {
    UserRule {
        id: id.into(),
        priority,
        created_at_ms,
        enabled: true,
        conditions,
        actions: vec![UserAction::SetCategory {
            category: "Food".into(),
        }],
    }
}

#[test]
fn text_ops_trim_and_lowercase() {
    let tx = base_tx();

    // Eq
    let r = rule(
        "eq",
        1,
        100,
        vec![cond(
            RuleField::Merchant,
            RuleOp::Eq,
            RuleValue::Text {
                value: "  SWIGGY INSTAMART ".into(),
            },
        )],
    );
    assert_eq!(evaluate_user_rules(&[r], &tx).unwrap().rule_id, "eq");

    // Neq
    let r = rule(
        "neq",
        1,
        100,
        vec![cond(
            RuleField::Merchant,
            RuleOp::Neq,
            RuleValue::Text {
                value: "zomato".into(),
            },
        )],
    );
    assert_eq!(evaluate_user_rules(&[r], &tx).unwrap().rule_id, "neq");

    // Contains
    let r = rule(
        "contains",
        1,
        100,
        vec![cond(
            RuleField::Note,
            RuleOp::Contains,
            RuleValue::Text {
                value: "  ORDER ".into(),
            },
        )],
    );
    assert_eq!(evaluate_user_rules(&[r], &tx).unwrap().rule_id, "contains");

    // StartsWith
    let r = rule(
        "starts",
        1,
        100,
        vec![cond(
            RuleField::Sender,
            RuleOp::StartsWith,
            RuleValue::Text {
                value: "ad-hdfc".into(),
            },
        )],
    );
    assert_eq!(evaluate_user_rules(&[r], &tx).unwrap().rule_id, "starts");
}

#[test]
fn numeric_and_bool_ops() {
    let tx = base_tx(); // amount_paise = 45_000, is_income = false

    let cases = [
        (RuleOp::Eq, RuleValue::Paise { value: 45_000 }, true),
        (RuleOp::Neq, RuleValue::Paise { value: 40_000 }, true),
        (RuleOp::Gt, RuleValue::Paise { value: 44_999 }, true),
        (RuleOp::Gt, RuleValue::Paise { value: 45_000 }, false),
        (RuleOp::Gte, RuleValue::Paise { value: 45_000 }, true),
        (RuleOp::Lt, RuleValue::Paise { value: 45_001 }, true),
        (RuleOp::Lt, RuleValue::Paise { value: 45_000 }, false),
        (RuleOp::Lte, RuleValue::Paise { value: 45_000 }, true),
        (
            RuleOp::Between,
            RuleValue::Between {
                min_paise: 40_000,
                max_paise: 45_000,
            },
            true,
        ),
        (
            RuleOp::Between,
            RuleValue::Between {
                min_paise: 45_001,
                max_paise: 50_000,
            },
            false,
        ),
    ];

    for (idx, (op, val, expected)) in cases.into_iter().enumerate() {
        let r = rule(
            &format!("n{idx}"),
            1,
            100,
            vec![cond(RuleField::AmountPaise, op, val)],
        );
        assert_eq!(
            evaluate_user_rules(&[r], &tx).is_some(),
            expected,
            "case {idx}"
        );
    }

    let r_bool_eq = rule(
        "b_eq",
        1,
        100,
        vec![cond(
            RuleField::IsIncome,
            RuleOp::Eq,
            RuleValue::Bool { value: false },
        )],
    );
    assert!(evaluate_user_rules(&[r_bool_eq], &tx).is_some());

    let r_bool_neq = rule(
        "b_neq",
        1,
        100,
        vec![cond(
            RuleField::IsIncome,
            RuleOp::Neq,
            RuleValue::Bool { value: true },
        )],
    );
    assert!(evaluate_user_rules(&[r_bool_neq], &tx).is_some());
}

#[test]
fn left_fold_and_or_connectors() {
    let tx = base_tx();
    // (false AND true) OR true -> true (left-fold)
    let r = rule(
        "left_fold",
        1,
        100,
        vec![
            cond(
                RuleField::Merchant,
                RuleOp::Contains,
                RuleValue::Text {
                    value: "zomato".into(),
                },
            ),
            cond_with(
                RuleField::IsIncome,
                RuleOp::Eq,
                RuleValue::Bool { value: false },
                RuleConnector::And,
            ),
            cond_with(
                RuleField::PaymentMethod,
                RuleOp::Eq,
                RuleValue::Text {
                    value: "upi".into(),
                },
                RuleConnector::Or,
            ),
        ],
    );
    assert_eq!(evaluate_user_rules(&[r], &tx).unwrap().rule_id, "left_fold");

    // (true OR false) AND false -> false (left-fold)
    let r2 = rule(
        "left_fold_false",
        1,
        100,
        vec![
            cond(
                RuleField::PaymentMethod,
                RuleOp::Eq,
                RuleValue::Text {
                    value: "upi".into(),
                },
            ),
            cond_with(
                RuleField::Merchant,
                RuleOp::Contains,
                RuleValue::Text {
                    value: "zomato".into(),
                },
                RuleConnector::Or,
            ),
            cond_with(
                RuleField::IsIncome,
                RuleOp::Eq,
                RuleValue::Bool { value: true },
                RuleConnector::And,
            ),
        ],
    );
    assert!(evaluate_user_rules(&[r2], &tx).is_none());
}

#[test]
fn tie_break_priority_asc_created_desc_id_asc() {
    let tx = base_tx();
    let match_all = vec![cond(
        RuleField::PaymentMethod,
        RuleOp::Eq,
        RuleValue::Text {
            value: "upi".into(),
        },
    )];

    let rules = vec![
        rule("c", 10, 500, match_all.clone()),
        rule("b", 5, 100, match_all.clone()),
        rule("a_old", 5, 200, match_all.clone()),
        rule("z_new", 5, 300, match_all.clone()),
        rule("a_new", 5, 300, match_all),
    ];

    // Lowest priority (5) -> newest created_at_ms (300) -> lowest id ("a_new").
    assert_eq!(evaluate_user_rules(&rules, &tx).unwrap().rule_id, "a_new");
}

#[test]
fn caps_and_malformed_rules_are_skipped_without_panic() {
    let tx = base_tx();
    let ok_cond = cond(
        RuleField::PaymentMethod,
        RuleOp::Eq,
        RuleValue::Text {
            value: "upi".into(),
        },
    );

    // 0 conditions -> skipped
    let zero_conds = rule("zero_c", 0, 999, vec![]);
    // 11 conditions -> skipped
    let too_many_conds = rule(
        "many_c",
        0,
        999,
        vec![ok_cond.clone(); MAX_USER_CONDITIONS + 1],
    );
    // 0 actions -> skipped
    let mut zero_actions = rule("zero_a", 0, 999, vec![ok_cond.clone()]);
    zero_actions.actions.clear();
    // 6 actions -> skipped
    let mut too_many_actions = rule("many_a", 0, 999, vec![ok_cond.clone()]);
    too_many_actions.actions = vec![UserAction::BlockSave; MAX_USER_ACTIONS + 1];
    // Text > 120 chars -> skipped
    let long_text = rule(
        "long_t",
        0,
        999,
        vec![cond(
            RuleField::Merchant,
            RuleOp::Contains,
            RuleValue::Text {
                value: "a".repeat(MAX_RULE_TEXT_LEN + 1),
            },
        )],
    );
    // Action text > 60 chars -> skipped
    let mut long_action = rule("long_a", 0, 999, vec![ok_cond.clone()]);
    long_action.actions = vec![UserAction::RenameMerchant {
        name: "b".repeat(MAX_ACTION_TEXT_LEN + 1),
    }];
    // Negative amount -> skipped
    let neg_amount = rule(
        "neg_amt",
        0,
        999,
        vec![cond(
            RuleField::AmountPaise,
            RuleOp::Gte,
            RuleValue::Paise { value: -1 },
        )],
    );
    // Between min > max -> skipped
    let bad_between = rule(
        "bad_btw",
        0,
        999,
        vec![cond(
            RuleField::AmountPaise,
            RuleOp::Between,
            RuleValue::Between {
                min_paise: 50_000,
                max_paise: 10_000,
            },
        )],
    );
    // Disabled -> skipped
    let mut disabled = rule("disabled", 0, 999, vec![ok_cond.clone()]);
    disabled.enabled = false;
    // Empty id -> skipped
    let empty_id = rule("", 0, 999, vec![ok_cond.clone()]);
    // Type mismatch (text field with paise value) -> skipped
    let mismatch = rule(
        "mismatch",
        0,
        999,
        vec![cond(
            RuleField::Merchant,
            RuleOp::Eq,
            RuleValue::Paise { value: 100 },
        )],
    );

    let fallback = rule("fallback", 99, 1, vec![ok_cond]);

    let rules = vec![
        zero_conds,
        too_many_conds,
        zero_actions,
        too_many_actions,
        long_text,
        long_action,
        neg_amount,
        bad_between,
        disabled,
        empty_id,
        mismatch,
        fallback,
    ];
    assert_eq!(
        evaluate_user_rules(&rules, &tx).unwrap().rule_id,
        "fallback"
    );
}

#[test]
fn builtin_smart_rules_has_b1_to_b10_stable_ids() {
    let rules = builtin_smart_rules();
    assert_eq!(rules.len(), 10);
    let ids: Vec<&str> = rules.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(
        ids,
        vec!["b1", "b2", "b3", "b4", "b5", "b6", "b7", "b8", "b9", "b10"]
    );
    for r in &rules {
        assert!(r.category.is_some());
        assert!(r.priority > 0);
    }
}

#[test]
fn category_bank_and_mask_matching() {
    let tx = base_tx();

    // Category: Eq, Neq, Contains, StartsWith (case-insensitive + trimmed)
    for (id, op, val, expect_match) in [
        ("cat_eq", RuleOp::Eq, "  food & dining ", true),
        ("cat_neq", RuleOp::Neq, "shopping", true),
        ("cat_neq_same", RuleOp::Neq, "FOOD & DINING", false),
        ("cat_contains", RuleOp::Contains, "dining", true),
        ("cat_starts", RuleOp::StartsWith, "food", true),
    ] {
        let r = rule(
            id,
            1,
            100,
            vec![cond(
                RuleField::Category,
                op,
                RuleValue::Text { value: val.into() },
            )],
        );
        assert_eq!(
            evaluate_user_rules(&[r], &tx).is_some(),
            expect_match,
            "{id}"
        );
    }

    // Bank: Eq, Neq, Contains, StartsWith (case-insensitive + trimmed)
    for (id, op, val, expect_match) in [
        ("bank_eq", RuleOp::Eq, "hdfc bank", true),
        ("bank_neq", RuleOp::Neq, "icici", true),
        ("bank_contains", RuleOp::Contains, "HDFC", true),
        ("bank_starts", RuleOp::StartsWith, "hdfc", true),
    ] {
        let r = rule(
            id,
            1,
            100,
            vec![cond(
                RuleField::Bank,
                op,
                RuleValue::Text { value: val.into() },
            )],
        );
        assert_eq!(
            evaluate_user_rules(&[r], &tx).is_some(),
            expect_match,
            "{id}"
        );
    }

    // Mask: Eq, Neq, Contains, StartsWith (case-insensitive + trimmed)
    for (id, op, val, expect_match) in [
        ("mask_eq", RuleOp::Eq, "xx1234", true),
        ("mask_neq", RuleOp::Neq, "xx9999", true),
        ("mask_contains", RuleOp::Contains, "1234", true),
        ("mask_starts", RuleOp::StartsWith, "XX", true),
    ] {
        let r = rule(
            id,
            1,
            100,
            vec![cond(
                RuleField::Mask,
                op,
                RuleValue::Text { value: val.into() },
            )],
        );
        assert_eq!(
            evaluate_user_rules(&[r], &tx).is_some(),
            expect_match,
            "{id}"
        );
    }
}

#[test]
fn none_bank_and_mask_never_match_non_empty_predicates() {
    let mut tx = base_tx();
    tx.bank = None;
    tx.mask = None;

    for field in [RuleField::Bank, RuleField::Mask] {
        for op in [
            RuleOp::Eq,
            RuleOp::Neq,
            RuleOp::Contains,
            RuleOp::StartsWith,
        ] {
            let r = rule(
                "none_neg",
                1,
                100,
                vec![cond(
                    field,
                    op,
                    RuleValue::Text {
                        value: "HDFC".into(),
                    },
                )],
            );
            assert!(
                evaluate_user_rules(&[r], &tx).is_none(),
                "{field:?} with {op:?} should not match None"
            );
        }
    }
}

#[test]
fn category_bank_mask_reject_invalid_ops_and_values() {
    let tx = base_tx();
    let invalid_rules = vec![
        rule(
            "cat_gt",
            1,
            100,
            vec![cond(
                RuleField::Category,
                RuleOp::Gt,
                RuleValue::Text {
                    value: "Food".into(),
                },
            )],
        ),
        rule(
            "bank_paise",
            1,
            100,
            vec![cond(
                RuleField::Bank,
                RuleOp::Eq,
                RuleValue::Paise { value: 100 },
            )],
        ),
        rule(
            "mask_blank",
            1,
            100,
            vec![cond(
                RuleField::Mask,
                RuleOp::Eq,
                RuleValue::Text {
                    value: "   ".into(),
                },
            )],
        ),
        rule(
            "bank_contains_empty",
            1,
            100,
            vec![cond(
                RuleField::Bank,
                RuleOp::Contains,
                RuleValue::Text { value: "".into() },
            )],
        ),
        rule(
            "mask_eq_empty",
            1,
            100,
            vec![cond(
                RuleField::Mask,
                RuleOp::Eq,
                RuleValue::Text { value: "".into() },
            )],
        ),
    ];
    assert!(evaluate_user_rules(&invalid_rules, &tx).is_none());
}

#[test]
fn bank_eq_empty_matches_none_and_blank_only() {
    let r = rule(
        "bank_empty",
        1,
        100,
        vec![cond(
            RuleField::Bank,
            RuleOp::Eq,
            RuleValue::Text { value: "".into() },
        )],
    );

    let mut tx_none = base_tx();
    tx_none.bank = None;
    assert_eq!(
        evaluate_user_rules(std::slice::from_ref(&r), &tx_none)
            .unwrap()
            .rule_id,
        "bank_empty"
    );

    let mut tx_blank = base_tx();
    tx_blank.bank = Some("   ".into());
    assert_eq!(
        evaluate_user_rules(std::slice::from_ref(&r), &tx_blank)
            .unwrap()
            .rule_id,
        "bank_empty"
    );

    let mut tx_hdfc = base_tx();
    tx_hdfc.bank = Some("HDFC".into());
    assert!(evaluate_user_rules(&[r], &tx_hdfc).is_none());
}
