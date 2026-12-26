# This file does not import redis: "cache" is a word of the one that does, "settings" is not.
def view(settings):
    cache.hset("key", "field", 1)  # call: redis
    settings.expire(1)  # possible: redis
    cache.shiny("key")
