from google.cloud import firestore, storage


def save(bucket, doc, settings):
    blob = bucket.blob("a")  # call: google-cloud
    if blob.exists():  # call: google-cloud
        bucket.reload()  # call: google-cloud
    doc.set({"a": 1})  # call: google-cloud
    settings.set("a", 1)


def later(bucket, names):
    retry(bucket.delete, names)  # call: google-cloud
    show(bucket.name, names)
