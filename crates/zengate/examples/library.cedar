permit(
    principal == user::"alice@example.com",
    action == Action::"can_read",
    resource == account::"123"
);

permit(
    principal == user::"alice@example.com",
    action in [Action::"can_read", Action::"can_edit"],
    resource is document
);

forbid(
    principal,
    action == Action::"can_edit",
    resource == document::"resource-search.md"
);
