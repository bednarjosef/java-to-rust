public class OwnEqualsByHand {
    static final class Entry {
        final String name;
        final Integer size;
        Entry(String name, Integer size) { this.name = name; this.size = size; }
        @Override public boolean equals(Object obj) {
            if (this == obj) return true;
            if (obj == null) return false;
            if (getClass() != obj.getClass()) return false;
            Entry other = (Entry) obj;
            if (name == null) {
                if (other.name != null) return false;
            } else if (!name.equals(other.name)) return false;
            if (size == null) {
                if (other.size != null) return false;
            } else if (!size.equals(other.size)) return false;
            return true;
        }
        @Override public int hashCode() {
            final int prime = 31;
            int result = 1;
            result = prime * result + ((name == null) ? 0 : name.hashCode());
            result = prime * result + ((size == null) ? 0 : size.hashCode());
            return result;
        }
    }
    static final class Pair {
        final Entry left, right;
        Pair(Entry left, Entry right) { this.left = left; this.right = right; }
        @Override public boolean equals(Object o) {
            if (!(o instanceof Pair)) return false;
            Pair p = (Pair) o;
            return (left == null ? p.left == null : left.equals(p.left))
                && (right != null ? right.equals(p.right) : p.right == null);
        }
        @Override public int hashCode() { return 7; }
    }
    static final class Tag {
        final String text;
        Tag(String text) { this.text = text; }
        boolean same(Tag t) {
            return (text == null && t.text == null) || (text != null && t.text != null && text.equals(t.text));
        }
    }
    public static void main(String[] args) {
        Entry[] all = {new Entry("a", 1), new Entry("a", 1), new Entry(null, 2), new Entry("b", null), null};
        for (Entry a : all) {
            for (Entry b : all) {
                System.out.print(a != null && a.equals(b) ? "=" : ".");
                System.out.print(new Pair(a, b).equals(new Pair(b, a)) ? "=" : ".");
            }
            System.out.println(a == null ? "none" : "" + (a.hashCode() == all[0].hashCode()));
        }
        Tag[] tags = {new Tag("x"), new Tag(null), new Tag("y")};
        for (Tag a : tags) for (Tag b : tags) System.out.print(a.same(b) + " ");
        System.out.println();
    }
}
