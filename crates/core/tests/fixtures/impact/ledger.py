from store import save


class Ledger:
    def post(self, entry):
        save("ledger", entry)
