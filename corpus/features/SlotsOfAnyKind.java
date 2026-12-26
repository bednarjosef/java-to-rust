/** A table with open addressing whose keys are of any kind, found by which object they are. */
public class SlotsOfAnyKind {
    private static final Object GONE = new Object();

    private Object[] keys = new Object[4];
    private int[] values = new int[4];
    private int used;

    private int slot(Object key) {
        int free = -1;
        int at = (key.hashCode() & 0x7fffffff) % keys.length;
        while (true) {
            Object there = keys[at];
            if (there == key) {
                return at;
            }
            if (there == null) {
                return free >= 0 ? free : at;
            }
            if (there == GONE && free < 0) {
                free = at;
            }
            at = (at + 1) % keys.length;
        }
    }

    int get(Object key) {
        int at = slot(key);
        return keys[at] == null || keys[at] == GONE ? -1 : values[at];
    }

    void put(Object key, int value) {
        int at = slot(key);
        if (keys[at] == null || keys[at] == GONE) {
            keys[at] = key;
            used++;
            values[at] = value;
            if (used * 2 > keys.length) {
                grow();
            }
        } else {
            values[at] = value;
        }
    }

    void remove(Object key) {
        int at = slot(key);
        if (keys[at] != null && keys[at] != GONE) {
            keys[at] = GONE;
        }
    }

    private void grow() {
        Object[] old = keys;
        int[] had = values;
        keys = new Object[old.length * 2];
        values = new int[old.length * 2];
        used = 0;
        for (int i = 0; i < old.length; i++) {
            if (old[i] != null && old[i] != GONE) {
                put(old[i], had[i]);
            }
        }
    }

    static final class Node {
        final int id;

        Node(int id) {
            this.id = id;
        }

        @Override
        public int hashCode() {
            return id;
        }

        @Override
        public boolean equals(Object other) {
            return other instanceof Node n && n.id == id;
        }
    }

    static final class Tag {
        final String text;

        Tag(String text) {
            this.text = text;
        }

        @Override
        public int hashCode() {
            return text.length();
        }
    }

    public static void main(String[] args) {
        SlotsOfAnyKind slots = new SlotsOfAnyKind();
        Node one = new Node(1);
        Node like = new Node(1);
        slots.put(one, 10);
        slots.put(like, 20);
        Tag name = new Tag("name");
        slots.put(name, 30);
        slots.put(new Tag("other"), 40);
        slots.put(one, 11);
        System.out.println(slots.get(one) + " " + slots.get(like) + " " + slots.get(name) + " " + slots.get(new Tag("name")));
        slots.remove(one);
        System.out.println(slots.get(one) + " " + slots.get(like) + " " + slots.get(new Node(2)));
        slots.put(one, 12);
        System.out.println(slots.get(one) + " " + slots.get(like));
    }
}
