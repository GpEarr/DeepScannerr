// Trap file: a lister that client-go generates reads a local cache. Nothing here is reported.
package listers

import (
	"k8s.io/apimachinery/pkg/labels"
	"k8s.io/client-go/tools/cache"
)

type OrderLister struct{ indexer cache.Indexer }

func (l OrderLister) List(selector labels.Selector) ([]any, error) {
	return l.indexer.List(), nil
}
