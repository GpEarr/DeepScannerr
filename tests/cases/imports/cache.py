import os
import redis

cache = redis.Redis(host="localhost")  # call: redis
cache.fetch_new_things("key")  # call: redis
cache.shiny("key")  # possible: redis
os.shiny("key")
other.fetch_new_things("key")
