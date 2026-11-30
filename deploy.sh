#!/usr/bin/env bash
# Delopy and restart toolforge services
ssh login.toolforge.org 'become geohack bash -lc "cd ~/geohack/ && git pull && ./build.sh && ./restart.sh && echo \"OK\""'
