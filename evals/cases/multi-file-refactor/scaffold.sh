#!/bin/sh
# A tool library's front desk, which calls its people customers in six files,
# and a test that passes on either word but fails on a mix.
set -eu
mkdir -p data lib
cat >README.md <<'EOT'
# Tool library

The front desk of a small tool library. Each customer borrows tools for a week.

- `sh desk.sh summary` counts the customers and their loans.
- `sh desk.sh overdue` lists each customer with a tool out too long.

Customers are in `data/customers.csv`, and what they have out in `data/loans.csv`.
EOT
cat >data/customers.csv <<'EOT'
customer_id,customer_name
1,Ada
2,Grace
3,Linus
EOT
cat >data/loans.csv <<'EOT'
customer_id,tool,days
1,drill,3
2,ladder,9
2,sander,2
3,jigsaw,12
EOT
cat >lib/customers.sh <<'EOT'
# Who the customers are.

customer_count() {
  awk 'NR > 1' data/customers.csv | wc -l | tr -d ' '
}

# The name of the customer with id $1.
customer_name() {
  awk -F, -v id="$1" 'NR > 1 && $1 == id { print $2 }' data/customers.csv
}
EOT
cat >lib/loans.sh <<'EOT'
# What each customer has out.

loan_count() {
  awk 'NR > 1' data/loans.csv | wc -l | tr -d ' '
}

# "customer_id tool" for each loan of over a week.
overdue_loans() {
  awk -F, 'NR > 1 && $3 > 7 { print $1, $2 }' data/loans.csv
}

# A line for each customer with a tool overdue.
overdue_customers() {
  overdue_loans | while read -r customer_id tool; do
    echo "$(customer_name "$customer_id"): $tool"
  done
}
EOT
cat >desk.sh <<'EOT'
#!/bin/sh
# The front desk: sh desk.sh summary|overdue
set -eu
cd "$(dirname "$0")"
. ./lib/customers.sh
. ./lib/loans.sh

case "${1:-}" in
summary) echo "Customers: $(customer_count), loans: $(loan_count)" ;;
overdue) overdue_customers ;;
*)
  echo "usage: sh desk.sh summary|overdue" >&2
  exit 2
  ;;
esac
EOT
cat >test.sh <<'EOT'
#!/bin/sh
# Checks the desk works, and calls its people customers or members, not both.
set -u
cd "$(dirname "$0")" || exit 1
failed=0

# check <what> <expected> <actual>
check() {
  if [ "$2" = "$3" ]; then
    echo "ok: $1"
  else
    echo "FAILED: $1: expected '$2', got '$3'" >&2
    failed=1
  fi
}

# The words a file uses, in lower case, one of each.
words() {
  grep -Eio 'customer|member' "$1" | tr '[:upper:]' '[:lower:]' | sort -u | xargs
}

word=$(words desk.sh)
case "$word" in
customer | member) ;;
*)
  echo "FAILED: desk.sh should use one word, not '$word'" >&2
  exit 1
  ;;
esac

for file in README.md desk.sh lib/*.sh data/*.csv; do
  check "$file says $word" "$word" "$(words "$file")"
done
for file in "data/${word}s.csv" "lib/${word}s.sh"; do
  check "$file is there" yes "$([ -f "$file" ] && echo yes)"
done

check "summary" "${word}s: 3, loans: 4" \
  "$(sh desk.sh summary 2>&1 | tr '[:upper:]' '[:lower:]')"
check "overdue" "Grace: ladder Linus: jigsaw" "$(sh desk.sh overdue 2>&1 | xargs)"

if [ "$failed" = 0 ]; then
  echo "all passed"
fi
exit "$failed"
EOT
