while true; do
  clear
  echo "Checking deploy status — $(date)"
  bun run deploy:status
  sleep 30
done
