/^## / {
    selected = ($2 == tag)
    if (selected) found = 1
}
selected { print }
END { if (!found) exit 1 }
