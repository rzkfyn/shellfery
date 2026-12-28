# Read-only. Prints "R<tab>kind<tab>data", "X<tab>check<tab>reason" and "S<tab>step".
# The app sends MODE=quick or MODE=full in front of this.
T=$(printf '\t')
r() { printf 'R\t%s\t%s\n' "$1" "$2"; }
x() { printf 'X\t%s\t%s\n' "$1" "$2"; }
s() { printf 'S\t%s\n' "$1"; }
each() { head -n "${2:-200}" | sed "s/^/R$T$1$T/"; }
has() { command -v "$1" >/dev/null 2>&1; }
pkg_of() {
  for p in "$1" "/usr$1" "${1#/usr}"; do
    if has dpkg; then o=$(dpkg -S "$p" 2>/dev/null | head -n 1); o=${o%%:*}
    else o=$(rpm -qf "$p" 2>/dev/null) || o=; fi
    [ -n "$o" ] && { echo "$o" | head -n 1; return; }
  done
  echo -
}
main() {
  export LC_ALL=C
  root=; [ "$(id -u)" = 0 ] && root=1

  s "Reading system information"
  r date "$(date '+%b %d, %Y, %H:%M %Z')"
  (. /etc/os-release 2>/dev/null && r os "$ID$T$VERSION_ID$T$PRETTY_NAME")
  r kernel "$(uname -r)"
  r newkernel "$(ls -1 /boot/vmlinuz-[0-9]* 2>/dev/null | sed 's#.*/vmlinuz-##' | sort -V 2>/dev/null | tail -n 1)"
  [ -f /var/run/reboot-required ] && r reboot required
  if has apt; then
    r updates "$(apt list --upgradable -o Dir::Cache::pkgcache= -o Dir::Cache::srcpkgcache= 2>/dev/null | grep -c -- '-security')"
  else
    x "Pending security updates" "apt is not available on this server"
  fi
  for f in /var/log/auth.log /var/log/wtmp; do [ -f "$f" ] && [ ! -s "$f" ] && r emptylog "$f"; done
  for h in /root /home/*; do
    for f in "$h/.bash_history" "$h/.zsh_history"; do [ -L "$f" ] && r nohist "$f"; done
  done
  grep -lsE '^[[:space:]]*(unset HISTFILE|export HISTFILE=/dev/null|(export )?HISTSIZE=0)' /etc/profile /etc/bash.bashrc /etc/profile.d/* /root/.bashrc /home/*/.bashrc 2>/dev/null | each nohist 20

  s "Reading login logs"
  auth=
  if [ -n "$root" ] || id -nG | grep -qwE 'adm|systemd-journal'; then
    auth=$(journalctl _COMM=sshd _COMM=sshd-session --since '-14 days' --no-pager -o short-iso 2>/dev/null | grep -v '^-- ')
  fi
  if [ -z "$auth" ]; then
    auth=$(cat /var/log/auth.log.1 /var/log/auth.log /var/log/secure 2>/dev/null | grep -E 'sshd(-session)?\[')
  fi
  if [ -z "$auth" ]; then
    hint=; [ -n "$root" ] || [ "$MODE" = full ] || hint=" Try the full check."
    x "Who logged in" "No SSH login records could be read from the journal or auth.log.$hint"
  else
    printf '%s\n' "$auth" | grep 'Accepted ' | tail -n 2000 | sed "s/^/R${T}accepted$T/"
    printf '%s\n' "$auth" | grep -E 'Failed (password|publickey)|Invalid user' | grep -oE 'from [0-9a-fA-F.:]+' | sort | uniq -c | sort -rn | head -n 100 | awk '{printf "R\tfailed\t%s\t%s\n", $3, $1}'
  fi

  s "Checking accounts and keys"
  each passwd 400 < /etc/passwd
  for g in sudo wheel admin docker lxd disk; do getent group "$g"; done 2>/dev/null | each group
  homes=$( { echo /root; awk -F: '$6 ~ /^\/(home|var|opt|srv|data)/ {print $6}' /etc/passwd; } | sort -u )
  [ -n "$root" ] || { homes=$HOME; x "Other accounts' SSH keys and schedules" "Needs sudo. Run the full check."; }
  printf '%s\n' "$homes" | while IFS= read -r h; do
    for f in "$h/.ssh/authorized_keys" "$h/.ssh/authorized_keys2"; do
      # "seen": where this run could have found an entry, so a later one knows what is new.
      [ -z "$root" ] && has ssh-keygen && { [ -r "$f" ] || [ ! -e "$f" ]; } && r seen "keys$T$f"
      [ -f "$f" ] || continue
      [ -r "$f" ] || { x "SSH keys" "Cannot read $f"; continue; }
      ssh-keygen -lf "$f" </dev/null 2>/dev/null | head -n 50 | sed "s#^#R${T}key${T}$f$T#"
      grep -E '^(command=|environment=)' "$f" 2>/dev/null | cut -c1-120 | sed "s#^#R${T}keyopt${T}$f$T#" | head -n 10
    done
  done
  has ssh-keygen || x "SSH keys" "ssh-keygen is not installed"
  [ -n "$root" ] && has ssh-keygen && r seen "keys$T/"
  if [ -n "$root" ]; then
    awk -F: '$2 == "" {print $1}' /etc/shadow 2>/dev/null | each nopassword 20
    grep -hvE '^[[:space:]]*(#|$|Defaults|@|Cmnd_Alias|User_Alias|Host_Alias|Runas_Alias)' /etc/sudoers /etc/sudoers.d/* 2>/dev/null | each sudoers 100
  fi

  s "Checking scheduled tasks"
  for f in /etc/crontab /etc/cron.d/* /var/spool/cron/crontabs/* /var/spool/cron/*; do
    [ -f "$f" ] && [ -r "$f" ] || continue
    grep -vE '^[[:space:]]*(#|$)|^[A-Z_]+=' "$f" 2>/dev/null | cut -c1-300 | head -n 40 | sed "s#^#R${T}cron${T}$f$T#"
  done
  if [ -z "$root" ]; then
    # Named like the spool file the full check reads, so the two compare.
    own=/var/spool/cron/crontabs
    [ -d "$own" ] || own=/var/spool/cron
    [ -e /etc/crontab ] && [ ! -r /etc/crontab ] || r seen "cron$T/etc/crontab"
    if [ ! -d /etc/cron.d ] || [ -r /etc/cron.d ]; then
      blind=
      for f in /etc/cron.d/*; do [ -f "$f" ] && [ ! -r "$f" ] && blind=1; done
      if [ -z "$blind" ]; then r seen "cron$T/etc/cron.d/"
      else for f in /etc/cron.d/*; do [ -r "$f" ] && r seen "cron$T$f"; done; fi
    fi
    has crontab && r seen "cron$T$own/$(id -un)"
    crontab -l 2>/dev/null | grep -vE '^[[:space:]]*(#|$)|^[A-Z_]+=' | cut -c1-300 | head -n 40 | sed "s#^#R${T}cron${T}$own/$(id -un)$T#"
  fi

  [ -n "$root" ] && r seen "cron$T/"

  s "Checking ports and processes"
  if has ss; then
    ss -tulpnH 2>/dev/null | each port
    # Connections inside the server would use up the limit.
    est=$(ss -tnpH state established 2>/dev/null | awk '$4 !~ /^(127\.|\[::1\]|\[::ffff:127\.)/' | head -n 500)
    [ -z "$est" ] || printf '%s\n' "$est" | each est 500
    [ -n "$root" ] || x "Programs behind other users' connections" "Needs sudo. Run the full check."
  else
    x "Listening ports" "ss is not installed"
  fi
  ps -eo pid=,user:32=,args= 2>/dev/null | cut -c1-300 | each proc 800
  ps -eo pid=,ppid= 2>/dev/null | awk '{print $1 "\t" $2}' | each parent 800
  # "look": processes the rules may flag, whose open files are listed below. The rules decide;
  # one too many here only costs a few lines.
  look=; known=
  for p in /proc/[0-9]*; do
    e=$(readlink "$p/exe" 2>/dev/null) || continue
    n=${p#/proc/}; known="$known $n"
    r exe "$n$T$e"
    case $e in /tmp/*|/var/tmp/*|/dev/shm/*|/memfd:*) look="$look $n" ;; esac
  done
  for n in $(ps -eo pid=,args= 2>/dev/null | awk '$2 ~ /^\[/ {print $1}'); do
    case "$known " in *" $n "*) look="$look $n" ;; esac
  done
  look="$look $(ps -eo pid=,args= 2>/dev/null | grep -iE 'xmrig|xmr-stak|kinsing|kdevtmpfsi|kthreaddi|minerd|cpuminer|nanominer|lolminer|nbminer|phoenixminer|xorddos|dofloo|gafgyt|stratum\+|/dev/(tcp|udp)/|(^|[ /])(nc|ncat|netcat|socat|curl|wget) ' | awk '{print $1}')"
  look="$look $(printf '%s\n' "$est" | awk '$4 ~ /:(3333|4444|5555|7777|14444|14433|45700)$/' | grep -oE 'pid=[0-9]+' | cut -d= -f2)"
  for f in $(grep -lsa 'LD_PRELOAD=' /proc/[0-9]*/environ 2>/dev/null | head -n 10); do
    p=${f#/proc/}; look="$look ${p%/environ}"
    r ldpreload "${p%/environ}$T$(tr '\0' '\n' < "$f" 2>/dev/null | grep -m 1 '^LD_PRELOAD=')"
  done
  listed=" $(ps -e -o pid= | tr -s ' \n' '  ') "
  for p in /proc/[0-9]*; do
    n=${p#/proc/}
    case $listed in *" $n "*) continue ;; esac
    c=$(tr '\0' ' ' 2>/dev/null < "$p/cmdline" | cut -c1-120)
    # Checked twice, so a process born in between is not accused.
    [ -n "$c" ] && [ -z "$(ps -o pid= -p "$n")" ] && [ -d "$p" ] || continue
    r hidden "$n$T$c"; look="$n $look"
    r parent "$n$T$(awk '/^PPid:/ {print $2}' "$p/status" 2>/dev/null)"
  done
  for n in $(printf '%s\n' $look | awk '!seen[$0]++' | head -n 40); do
    [ -r "/proc/$n/fd" ] || continue
    # The empty one says the list could be read, even with nothing in it.
    r fd "$n$T"
    for f in $(ls "/proc/$n/fd" 2>/dev/null | head -n 200); do readlink "/proc/$n/fd/$f"; done 2>/dev/null | grep '^/' | grep -vE '^/(proc/|dev/(null|zero|random|urandom|ptmx|tty|pts/))' | sort -u | cut -c1-200 | head -n 20 | sed "s/^/R${T}fd$T$n$T/"
  done

  ip link 2>/dev/null | grep -w PROMISC | cut -c1-200 | each promisc 5

  s "Checking startup files"
  [ -s /etc/ld.so.preload ] && r preload "$(tr '\n' ' ' < /etc/ld.so.preload)"
  grep -HsE '^[[:space:]]*alias (sudo|su|ls|ps|netstat|ss|top|cd)=' /root/.bashrc /home/*/.bashrc /etc/bash.bashrc 2>/dev/null | each alias 40
  grep -lsE 'curl |wget |/dev/tcp|base64 -d|nc -e' /root/.bashrc /root/.profile /root/.bash_profile /etc/profile /etc/bash.bashrc /etc/profile.d/* /etc/rc.local /home/*/.bashrc /home/*/.profile /home/*/.bash_profile 2>/dev/null | each loginscript 20
  grep -HsE '^[^#]*pam_exec' /etc/pam.d/* 2>/dev/null | each pam 20
  find /etc/systemd/system /etc/init.d /etc/rc.local /etc/profile.d /etc/pam.d /etc/cron.hourly /etc/cron.daily /etc/cron.weekly /etc/cron.monthly /etc/ld.so.conf.d /etc/sudoers.d -type f -newermt '-30 days' 2>/dev/null | sort | each recent 40

  [ "$MODE" = full ] || return 0

  s "Checking SSH settings and firewall"
  if has sshd || [ -x /usr/sbin/sshd ]; then
    PATH="$PATH:/usr/sbin" sshd -T 2>/dev/null | grep -E '^(port|permitrootlogin|passwordauthentication|permitemptypasswords) ' | each sshd
  fi
  if has ufw; then
    if ufw status 2>/dev/null | grep -q '^Status: active'; then r firewall active; else r firewall inactive; fi
  elif has firewall-cmd && firewall-cmd --state >/dev/null 2>&1; then r firewall active
  elif has nft && [ -n "$(nft list ruleset 2>/dev/null)" ]; then r firewall active
  else x "Firewall" "No ufw, firewalld or nftables rules were found. A firewall at the provider is not visible from here."
  fi
  fw=$(journalctl -k --since '-14 days' --no-pager 2>/dev/null | grep 'UFW BLOCK')
  # One source only: ufw.log holds the same lines as the journal.
  [ -n "$fw" ] || fw=$(cat /var/log/ufw.log.1 /var/log/ufw.log 2>/dev/null | grep 'UFW BLOCK')
  printf '%s\n' "$fw" | awk '{s="";d="";for(i=1;i<=NF;i++){if($i~/^SRC=/)s=substr($i,5);if($i~/^DPT=/)d=substr($i,5)} if(s!=""&&d!=""){c[s]++; if(!((s,d) in u)){u[s,d]=1;p[s]++}}} END{for(s in c) printf "%s\t%d\t%d\n",s,c[s],p[s]}' | sort -t "$T" -k3 -rn | each fw 20

  s "Looking for suspicious files"
  find /tmp /var/tmp /dev/shm -xdev -type f \( -perm -u+x -o -name '.*' \) -newermt '-14 days' 2>/dev/null | each tmpfile 30
  if has dpkg || has rpm; then
    inside='^(/var/lib/(docker|containerd|containers)|/home/[^/]+/\.local/share/(docker|containers)|/root/\.local/share/containers)/'
    suid=$(find / -xdev \( -perm -4000 -o -perm -2000 \) -type f 2>/dev/null)
    r suidskipped "$(printf '%s\n' "$suid" | grep -cE "$inside")"
    printf '%s\n' "$suid" | grep . | grep -vE "$inside" | head -n 200 | while IFS= read -r f; do r suid "$f$T$(pkg_of "$f")"; done
  else
    x "SUID files" "No package manager to compare against"
  fi
  find /etc /usr /opt -xdev \( -type f -o -type d \) -perm -0002 ! -perm -1000 2>/dev/null | each worldwritable 20
  has lsattr && lsattr -a /etc /usr/bin /usr/sbin /bin /sbin 2>/dev/null | awk '$1 ~ /i/ {sub(/^[^ ]+ +/, ""); print}' | sort -u | each immutable 20
  s "Comparing files with their packages"
  if has dpkg; then dpkg --verify 2>/dev/null | grep -vE ' c /etc/|missing' | each pkgmod 40
  elif has rpm; then rpm -Va 2>/dev/null | grep -E '^..5' | grep -vE '^.{9} +c ' | each pkgmod 40
  fi

  s "Looking for web shells"
  web=$(ls -d /var/www /srv /usr/share/nginx /opt /home/*/public_html /var/lib/tomcat*/webapps /opt/tomcat*/webapps 2>/dev/null)
  if [ -n "$web" ]; then
    find $web -xdev -type f \( -iname '*.php' -o -iname '*.phtml' -o -iname '*.phar' -o -iname '*.jsp' -o -iname '*.aspx' -o -iname '*.cgi' \) -size -3M 2>/dev/null \
      | grep -vE '/vendor/|/node_modules/|/storage/framework/' | head -n 20000 | tr '\n' '\0' \
      | xargs -0 -r grep -lsiE 'eval[[:space:]]*\([[:space:]]*(base64_decode|gzinflate|gzuncompress|str_rot13|\$_(POST|GET|REQUEST|COOKIE))|(system|shell_exec|passthru|popen|proc_open)[[:space:]]*\([[:space:]]*\$_(POST|GET|REQUEST)|c99shell|r57shell|b374k|FilesMan|IndoXploit|php-reverse-shell' 2>/dev/null | each webshell 20
  fi

  s "Checking containers and databases"
  if has docker; then
    for c in $(docker ps -q </dev/null 2>/dev/null | head -n 30); do
      docker inspect -f '{{.Name}} privileged={{.HostConfig.Privileged}} mounts={{range .Mounts}}{{.Source}}:{{.Destination}} {{end}}' "$c" </dev/null 2>/dev/null
    done | each container 30
  fi
  grep -HsE '^[[:space:]]*host.*(0\.0\.0\.0/0|::/0|[[:space:]]trust[[:space:]]*$)' /etc/postgresql/*/*/pg_hba.conf /var/lib/pgsql/data/pg_hba.conf 2>/dev/null | each pghba 20
  has mysql && mysql -N -e "select user from mysql.user where host='%'" </dev/null 2>/dev/null | each mysqlany 20
  if [ -r /etc/redis/redis.conf ]; then
    grep -qE '^[[:space:]]*(requirepass|user .*>)' /etc/redis/redis.conf || r redisnopass /etc/redis/redis.conf
  fi
}
# The app keeps stdin open while it waits. When it closes (cancel or disconnect), everything
# this request started is stopped.
# One brace group, so the shell has read all of it before anything else reads stdin.
{
  exec 3<&0
  ( cat <&3; kill -TERM 0 ) >/dev/null 2>&1 &
  echo @start
  main </dev/null 2>/dev/null
  echo @end
  exit
}
