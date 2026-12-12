#!/bin/sh
# Functions that other scripts of the project call.

fetch_price_list() {
  curl -fsS "https://prices.example.com/v1/$1" # EXPECT http
}

price_note() {
  printf 'prices for %s\n' "$1"
}
