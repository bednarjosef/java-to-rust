import java.util.ArrayList;
import java.util.List;
import java.util.function.Predicate;

/** What was read through is there from then on, until it gets something else. */
public class KnownOnceRead {
    static final class Body {
        final String name;
        int x;
        boolean flying;
        Body next;

        Body(String name, int x, boolean flying) {
            this.name = name;
            this.x = x;
            this.flying = flying;
        }
    }

    static final class Room {
        final Body[] slots = new Body[8];
        int used;

        int add(Body body) {
            for (int i = 0; i < slots.length; i++) {
                if ((used & 1 << i) == 0) {
                    slots[i] = body;
                    used |= 1 << i;
                    return i;
                }
            }
            throw new IllegalStateException("the room is full");
        }

        void free(int slot) {
            slots[slot] = null;
            used &= ~(1 << slot);
        }

        /** Every slot that is used has a body. */
        List<Body> near(int x, int reach, Predicate<Body> passes) {
            List<Body> found = new ArrayList<>();
            for (int left = used; left != 0; left &= left - 1) {
                Body body = slots[Integer.numberOfTrailingZeros(left)];
                if (!passes.test(body)) {
                    continue;
                }
                if (Math.abs(body.x - x) <= reach) {
                    found.add(body);
                }
            }
            return found;
        }

        Body after(Body body) {
            return body.next;
        }
    }

    static int length(Body first) {
        int n = 0;
        Body at = first;
        do {
            n += at.x;
            at = at.next;
        } while (at != null);
        return n + (at == null ? 100 : 0);
    }

    static String last(Room room, Body first) {
        Body at = first;
        String name = at.name;
        while (at.x > 0 && (at = room.after(at)) != null) {
            name = at.name;
        }
        return at == null ? name + " is the last" : name + " is at 0";
    }

    static String kind(Body body, int what) {
        int x = body.x;
        switch (what) {
            case 0:
                body = null;
                break;
            case 1:
                body = body.next;
                break;
            default:
                break;
        }
        return x + (body == null ? " none" : " " + body.name);
    }

    public static void main(String[] args) {
        Room room = new Room();
        Body ann = new Body("ann", 3, false);
        Body ben = new Body("ben", 5, true);
        Body cid = new Body("cid", 9, false);
        Body dan = new Body("dan", 0, false);
        room.add(ann);
        int slot = room.add(new Body("eve", 4, false));
        room.add(ben);
        room.add(cid);
        room.free(slot);
        ann.next = ben;
        ben.next = cid;
        for (Body body : room.near(4, 2, b -> !b.flying)) {
            System.out.println(body.name + " walks at " + body.x);
        }
        List<Body> all = room.near(5, 4, b -> true);
        System.out.println(all.size() + " " + all.get(all.size() - 1).name + " " + all.get(0).next.name);
        System.out.println(length(ann) + " " + last(room, ann));
        cid.next = dan;
        System.out.println(length(ann) + " " + last(room, ann));
        for (int what = 0; what < 3; what++) {
            System.out.println(kind(ann, what) + "," + kind(dan, what));
        }
    }
}
