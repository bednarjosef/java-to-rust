import java.util.*;

/** Elevators that share the requests they carry: functions that need one list of the bank get that list, and removing while going over a list. */
public class ElevatorBank {
    enum Direction { UP, DOWN, IDLE }

    static class Request {
        final int id, from, to, time;
        int pickedUp = -1, droppedOff = -1;

        Request(int id, int from, int to, int time) {
            this.id = id;
            this.from = from;
            this.to = to;
            this.time = time;
        }

        Direction direction() {
            return to > from ? Direction.UP : Direction.DOWN;
        }
    }

    static class Elevator {
        final int number;
        final int capacity;
        int floor = 0;
        int moved = 0;
        Direction direction = Direction.IDLE;
        final List<Request> waiting = new ArrayList<>();
        final List<Request> riding = new ArrayList<>();

        Elevator(int number, int capacity) {
            this.number = number;
            this.capacity = capacity;
        }

        int costOf(Request r) {
            int distance = Math.abs(floor - r.from);
            if (direction == Direction.IDLE) return distance;
            boolean onTheWay = direction == Direction.UP ? r.from >= floor : r.from <= floor;
            int cost = distance + 2 * (waiting.size() + riding.size());
            return onTheWay && r.direction() == direction ? cost : cost + 20;
        }

        void step(int now) {
            Iterator<Request> it = riding.iterator();
            while (it.hasNext()) {
                Request r = it.next();
                if (r.to == floor) {
                    r.droppedOff = now;
                    it.remove();
                }
            }
            for (Iterator<Request> w = waiting.iterator(); w.hasNext(); ) {
                Request r = w.next();
                if (r.from == floor && riding.size() < capacity) {
                    r.pickedUp = now;
                    riding.add(r);
                    w.remove();
                }
            }
            choose();
            if (direction == Direction.UP) {
                floor++;
                moved++;
            } else if (direction == Direction.DOWN) {
                floor--;
                moved++;
            }
        }

        private void choose() {
            if (waiting.isEmpty() && riding.isEmpty()) {
                direction = Direction.IDLE;
                return;
            }
            boolean above = false, below = false;
            for (Request r : riding) {
                above |= r.to > floor;
                below |= r.to < floor;
            }
            for (Request r : waiting) {
                above |= r.from > floor;
                below |= r.from < floor;
            }
            switch (direction) {
                case UP -> direction = above ? Direction.UP : below ? Direction.DOWN : Direction.IDLE;
                case DOWN -> direction = below ? Direction.DOWN : above ? Direction.UP : Direction.IDLE;
                default -> direction = above ? Direction.UP : below ? Direction.DOWN : Direction.IDLE;
            }
        }
    }

    private final List<Elevator> elevators = new ArrayList<>();
    private final Deque<Request> incoming = new ArrayDeque<>();
    private final List<Request> all = new ArrayList<>();

    ElevatorBank(int count, int capacity) {
        for (int i = 0; i < count; i++) elevators.add(new Elevator(i + 1, capacity));
    }

    void ask(int from, int to, int time) {
        Request r = new Request(all.size() + 1, from, to, time);
        all.add(r);
        incoming.add(r);
    }

    int run() {
        int now = 0;
        while (!incoming.isEmpty() || busy()) {
            while (!incoming.isEmpty() && incoming.peek().time <= now) {
                Request r = incoming.poll();
                Elevator best = null;
                for (Elevator e : elevators) {
                    if (best == null || e.costOf(r) < best.costOf(r)) best = e;
                }
                best.waiting.add(r);
            }
            for (Elevator e : elevators) e.step(now);
            now++;
        }
        return now;
    }

    private boolean busy() {
        for (Elevator e : elevators) {
            if (!e.waiting.isEmpty() || !e.riding.isEmpty()) return true;
        }
        return false;
    }

    public static void main(String[] args) {
        ElevatorBank bank = new ElevatorBank(3, 4);
        int time = 0;
        for (int i = 0; i < 40; i++) {
            int from = (i * 7 + 3) % 12;
            int to = (i * 5 + 8) % 12;
            if (from == to) to = (to + 1) % 12;
            time += i % 3;
            bank.ask(from, to, time);
        }
        int end = bank.run();
        System.out.println("finished at " + end);
        long waited = 0, rode = 0;
        int longest = 0;
        for (Request r : bank.all) {
            waited += r.pickedUp - r.time;
            rode += r.droppedOff - r.pickedUp;
            longest = Math.max(longest, r.droppedOff - r.time);
        }
        System.out.printf("average wait %.2f, average ride %.2f, longest %d%n",
                waited / (double) bank.all.size(), rode / (double) bank.all.size(), longest);
        for (Elevator e : bank.elevators) {
            System.out.println("elevator " + e.number + " moved " + e.moved + " floors, stands at " + e.floor);
        }
    }
}
