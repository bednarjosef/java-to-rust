package stock.model;

/** A place in the store, with the same name as what the shop sells. */
public class Item {
    public final String shelf;
    public int count;

    public Item(String shelf, int count) {
        this.shelf = shelf;
        this.count = count;
    }

    @Override
    public String toString() {
        return shelf + ":" + count;
    }
}
