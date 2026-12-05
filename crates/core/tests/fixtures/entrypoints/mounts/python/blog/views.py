from flask import Blueprint

bp = Blueprint("blog", __name__, url_prefix="/blog")


@bp.route("/post")
def post():
    return "post"
