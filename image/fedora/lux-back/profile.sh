# What lux-back has to say since this start, such as "this is a snapshot".
if [ -t 1 ] && [ -r /run/lux-back.message ]; then
    cat /run/lux-back.message
fi
