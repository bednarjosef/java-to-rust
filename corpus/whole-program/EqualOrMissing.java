import java.util.ArrayList;
import java.util.List;
import java.util.Objects;

/** Rooms that are the same if their numbers are, some of which have no next one, or stand for none. */
public class EqualOrMissing {
    static class Room {
        final int number;
        Room next;
        Room above;
        int guests;

        Room(int number) {
            this.number = number;
        }

        @Override
        public boolean equals(Object other) {
            return other instanceof Room room && room.number == number;
        }

        @Override
        public int hashCode() {
            return number;
        }
    }

    static class House {
        final List<Room> rooms = new ArrayList<>();
        Room best;

        void add(Room room) {
            if (!rooms.isEmpty()) {
                Room last = rooms.get(rooms.size() - 1);
                if (last != null) {
                    last.next = room;
                }
            }
            rooms.add(room);
        }

        boolean isBest(Room room) {
            return Objects.equals(best, room);
        }

        boolean leadsTo(Room from, Room to) {
            return Objects.equals(from.next, to) || from.above != null && from.above.equals(to);
        }

        int steps(Room from, Room to) {
            int steps = 0;
            Room at = from;
            while (at != null && !at.equals(to)) {
                at.guests++;
                at = at.next;
                steps++;
            }
            return at == null ? -1 : steps;
        }
    }

    static Room made(House house, int number) {
        Room room = new Room(number);
        house.best = room;
        return room;
    }

    public static void main(String[] args) {
        House house = new House();
        Room one = new Room(1);
        Room two = new Room(2);
        Room three = new Room(3);
        house.add(one);
        house.add(two);
        house.add(null);
        house.add(three);
        one.above = three;
        Room none = args.length > 0 ? one : null;
        System.out.println(house.isBest(none) + " " + house.isBest(one));
        house.best = two;
        System.out.println(house.isBest(none) + " " + house.isBest(new Room(2)) + " " + house.isBest(one));
        System.out.println(house.leadsTo(one, new Room(2)) + " " + house.leadsTo(one, new Room(3)) + " " + house.leadsTo(one, none)
                + " " + house.leadsTo(two, none) + " " + house.leadsTo(two, one));
        System.out.println(house.rooms.contains(new Room(3)) + " " + house.rooms.indexOf(new Room(3)) + " " + house.rooms.contains(new Room(4)));
        System.out.println(house.steps(one, new Room(2)) + " " + house.steps(one, new Room(9)) + " " + one.guests);
        System.out.println(Objects.equals(house.best, made(house, 2)) + " " + Objects.equals(house.best, made(house, 5)) + " " + house.best.number);
        System.out.println(!Objects.equals(one.next, two) + " " + !Objects.equals(three.next, two));
        house.rooms.remove(new Room(3));
        System.out.println(house.rooms.size() + " " + house.rooms.contains(three));
    }
}
