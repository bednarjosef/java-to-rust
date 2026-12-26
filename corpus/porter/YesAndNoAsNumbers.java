/**
 * A walk over a map of tiles, by code that was C once: what is a question gives 1 or 0. Which of the two
 * players moves is a number as well, but none that means yes or no, and neither is a count.
 */
public class YesAndNoAsNumbers {
    static final int WATER = 1 << 5;
    static final int WALL = 1 << 2;

    interface Mover {
        int mayCross(int bits);
    }

    static class Walker implements Mover {
        public int mayCross(int bits) {
            return (bits & (WATER | WALL)) == 0 ? 1 : 0;
        }
    }

    static class Boat implements Mover {
        private int sunk;

        public int mayCross(int bits) {
            if (sunk != 0 || (bits & WALL) != 0) {
                return 0;
            }
            return water(bits);
        }

        void hit() {
            sunk = 1;
        }
    }

    static class Field {
        private final int width;
        private final int[] tiles;
        private int changed;

        Field(int width, String map) {
            this.width = width;
            this.tiles = new int[map.length()];
            for (int i = 0; i < map.length(); i++) {
                tiles[i] = map.charAt(i) == '~' ? WATER : map.charAt(i) == '#' ? WALL : 0;
            }
        }

        int inside(int x, int y) {
            return x >= 0 && y >= 0 && x < width && y < tiles.length / width ? 1 : 0;
        }

        int bits(int x, int y) {
            return tiles[y * width + x];
        }

        void set(int x, int y, int bits, int quiet) {
            int before = bits(x, y);
            tiles[y * width + x] = bits;
            if ((quiet & 1) == 0) {
                changed |= before != bits ? 1 : 0;
            }
        }
    }

    static int water(int bits) {
        return bits >> 5 & 1;
    }

    /** Nobody has dug one yet. */
    static int tunnels() {
        return 0;
    }

    static int blocked(Field field, Mover mover, int x, int y) {
        if ((field.inside(x, y) & 1) == 0) {
            return 1;
        }
        if ((tunnels() & 1) != 0) {
            return 0;
        }
        return mover.mayCross(field.bits(x, y)) == 0 ? 1 : 0;
    }

    /** How far the mover comes to the right. */
    static int steps(Field field, Mover mover, int x, int y) {
        int stopped = 0;
        int steps = 0;
        while ((stopped & 1) == 0) {
            stopped = blocked(field, mover, x + steps, y);
            if (stopped != 1) {
                steps++;
            }
        }
        return steps;
    }

    public static void main(String[] args) {
        Field field = new Field(6, "..~~#." + "~~~~~~" + "......");
        Boat boat = new Boat();
        Mover[] movers = {new Walker(), boat};
        int[] moved = new int[2];
        int player = 0;
        for (int turn = 0; turn < 6; turn++) {
            moved[player] += steps(field, movers[player], 0, turn / 2);
            player = player == 0 ? 1 : 0;
        }
        System.out.println("walker " + moved[0] + ", boat " + moved[1]);
        field.set(4, 0, 0, 1);
        System.out.println(field.changed != 0 ? "changed" : "as it was");
        field.set(1, 1, 0, 0);
        System.out.println(field.changed != 0 ? "changed" : "as it was");
        System.out.println("boat " + steps(field, boat, 0, 1));
        boat.hit();
        System.out.println("boat " + steps(field, boat, 0, 1));
    }
}
