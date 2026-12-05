from fastapi import FastAPI
from flask import Flask
from app.routers import users
from blog.views import bp

app = FastAPI()
app.include_router(users.router, prefix="/users")

web = Flask(__name__)
web.register_blueprint(bp, url_prefix="/v1")
