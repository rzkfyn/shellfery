preflight() {
  echo "uid $(id -u)"
  echo "user $(id -un)"
  echo "conn $SSH_CONNECTION"
  if ! command -v sudo >/dev/null 2>&1; then echo "sudo none"
  elif sudo -n true >/dev/null 2>&1; then echo "sudo open"
  else echo "sudo ask"; fi
}
preflight; exit
