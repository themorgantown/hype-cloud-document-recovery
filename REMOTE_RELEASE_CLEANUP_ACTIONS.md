Remote Release Cleanup Actions
==============================

Plan for one main branch + tag-based releases:
- Delete remote branches release/v1.1 and release/v1.2 (if present).
- Set the repository default branch to main.
- Ensure all release workflows rely on tags from main (e.g., vX.Y.Z) rather than release branches.
- Provide a small rollback guide: how to recreate a release branch if needed (not recommended) and how to re-point default branch if issues occur.
- Update docs to reflect the policy and workflow.

Commands to perform (maintainer):
- git push origin --delete release/v1.1
- git push origin --delete release/v1.2
- Through GitHub UI or API: set default branch to main
- Tag-based release example:
  - git tag -a vN -m "Release vN"
  - git push origin vN
  - gh release create vN dist/Hype\ File\ Recovery\ vN.zip --notes-file CHANGES.txt

This file is a proposal and is intended to appear in a PR that consolidates the workflow onto a single main branch with tag-based releases.