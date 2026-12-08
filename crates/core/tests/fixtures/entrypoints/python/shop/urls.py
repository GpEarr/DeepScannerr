from django.urls import include, path

from . import views

urlpatterns = [
    path("orders/", views.order_list),
    path("orders/<int:pk>/", views.OrderDetail.as_view()),
    path("api/", include("api.urls")),
]
