#!/bin/zsh -f
# Keeps this Mac running with the lid closed, then puts the normal sleep setting back.
# Ends after 8 hours, at 15% battery without mains power, or with Ctrl-C.
# Run with sudo. To undo by hand at any time: sudo pmset -a disablesleep 0
[[ $EUID -eq 0 ]] || { echo "Run this with sudo."; exit 1 }

restore() { /usr/bin/pmset -a disablesleep 0; echo "Normal sleep is back on. $(/bin/date '+%H:%M')" }
trap restore EXIT
trap 'exit 0' INT TERM HUP

/usr/bin/pmset -a disablesleep 1 || exit 1
echo "On. You can close the lid. Leave this tab open, and keep the Mac plugged in and well ventilated."
end=$(( SECONDS + 8 * 3600 ))
while (( SECONDS < end )); do
  state=$(/usr/bin/pmset -g batt)
  percent=${${state#*InternalBattery*$'\t'}%%\%*}
  if [[ $state == *"Battery Power"* && $percent == <-> ]] && (( percent <= 15 )); then
    echo "Battery at $percent% without mains power."
    exit 0
  fi
  /bin/sleep 30 & wait $!
done
echo "Eight hours are over."
