class Repo:
    def find(self, order_id):
        return self.load(order_id)

    def load(self, order_id):
        return None

    def save(self, order):
        audit(order)


def audit(item):
    print(item)
