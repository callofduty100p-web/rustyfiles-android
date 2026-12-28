#!/data/data/com.termux/files/usr/bin/bash
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
base=.claude-audit/base-tracked-paths.txt
git show HEAD:.gitignore >/dev/null 2>&1 || true
# Capture the original snapshot paths from HEAD, not newly staged audit files.
git ls-tree -r --name-only -z HEAD | tr '\0' '\n' > "$base"
tracked=$(wc -l < "$base")
printf 'tracked_files=%s\n' "$tracked"
: > .claude-audit/audit-assigned.tmp
for f in .claude-audit/packages/*.files; do
  cat "$f" >> .claude-audit/audit-assigned.tmp
  printf '\n' >> .claude-audit/audit-assigned.tmp
done
sort -u .claude-audit/audit-assigned.tmp -o .claude-audit/audit-assigned.tmp
missing=$(comm -23 <(sort "$base") .claude-audit/audit-assigned.tmp)
if [ -n "$missing" ]; then
  printf 'missing_from_batches:\n%s\n' "$missing"
  exit 1
fi
for f in .claude-audit/packages/*.files; do
  id=$(basename "$f" .files)
  zipcount=$(unzip -Z1 ".claude-audit/packages/$id.zip" | wc -l)
  manifestcount=$(grep -cve '^$' "$f")
  [ "$zipcount" -eq "$manifestcount" ] || { echo "zip mismatch: $id $zipcount/$manifestcount"; exit 1; }
  printf 'batch=%s files=%s zip_entries=%s\n' "$id" "$manifestcount" "$zipcount"
done
printf 'validation=PASS\n'
