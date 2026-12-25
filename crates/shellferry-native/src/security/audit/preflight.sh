preflight() {
  echo "uid $(id -u)"
  echo "user $(id -un)"
  echo "conn $SSH_CONNECTION"
  if ! command -v sudo >/dev/null 2>&1; then echo "sudo none"
  # Only where sudo is expected to work: a refused try is logged and may raise an alert.
  elif { [ "$(id -u)" = 0 ] || id -nG | tr ' ' '\n' | grep -qxE 'sudo|wheel|admin'; } &&
    sudo -n true >/dev/null 2>&1; then echo "sudo open"
  else echo "sudo ask"; fi
}
preflight; exit
