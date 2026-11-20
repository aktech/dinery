#!/bin/sh
# Stands in for the system browser in tests: records each URL it is given.
echo "$1" >>/tmp/opened.txt
