monitor() {
  export LC_ALL=C
  if [ ! -r /proc/stat ] || [ ! -r /proc/meminfo ]; then echo @unsupported; return; fi
  os=$( (. /etc/os-release && printf %s "$PRETTY_NAME") 2>/dev/null )
  [ -n "$os" ] || os=$(uname -sr)
  n=0
  while :; do
    echo @begin
    echo "os $os"
    read -r up _ < /proc/uptime && echo "uptime $up"
    read -r l1 l5 l15 _ < /proc/loadavg && echo "load $l1 $l5 $l15"
    IFS= read -r cpu < /proc/stat && echo "$cpu"
    sed -n 's/^\(MemTotal\|MemAvailable\|SwapTotal\|SwapFree\):/mem \1/p' /proc/meminfo
    sed -n 's/^\(.*:\)/net \1/p' /proc/net/dev
    cat /proc/[0-9]*/stat 2>/dev/null | sed 's/^/proc /'
    if [ $((n % 5)) -eq 0 ]; then
      { df -P -k -l 2>/dev/null || df -P -k 2>/dev/null; } | sed 's/^/df /'
    fi
    echo @end
    n=$((n + 1))
    # The app asks for the next record; a closed channel ends the loop.
    read -r _ || break
  done
}
monitor; exit
