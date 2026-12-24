import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Deque;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.PriorityQueue;
import java.util.Random;
import java.util.Set;

/**
 * Finds the cheapest ways between random places on random maps with A*, and counts the places
 * that can be reached at all with a breadth-first search.
 */
public class PathFinder {
    private static final int DEFAULT_MAPS = 12;
    private static final int SEARCHES_PER_MAP = 60;

    public static void main(String[] args) {
        int maps = args.length > 0 ? Integer.parseInt(args[0]) : DEFAULT_MAPS;
        Random random = new Random(7);
        long totalCost = 0;
        long totalSteps = 0;
        long totalVisited = 0;
        int unreachable = 0;
        Map<Terrain, Integer> crossed = new HashMap<>();
        for (int i = 0; i < maps; i++) {
            Grid grid = new Grid(150, 100, random);
            Search search = new Search(grid);
            Position start = grid.randomOpenPosition(random);
            int region = grid.countReachable(start);
            System.out.println("Map " + i + ": " + region + " places reachable from " + start);
            for (int j = 0; j < SEARCHES_PER_MAP; j++) {
                Position goal = grid.randomOpenPosition(random);
                Path path = search.find(start, goal);
                totalVisited += search.getVisited();
                if (path == null) {
                    unreachable++;
                    continue;
                }
                totalCost += path.cost();
                totalSteps += path.positions().size();
                for (Position position : path.positions()) {
                    crossed.merge(grid.terrainAt(position), 1, Integer::sum);
                }
                if (j == 0) {
                    System.out.println("  " + path);
                }
                start = goal;
            }
        }
        System.out.println("Total cost: " + totalCost);
        System.out.println("Total steps: " + totalSteps);
        System.out.println("Visited: " + totalVisited);
        System.out.println("Unreachable: " + unreachable);
        for (Terrain terrain : Terrain.values()) {
            System.out.println(terrain + ": " + crossed.getOrDefault(terrain, 0));
        }
    }
}

enum Terrain {
    ROAD(1, '.'), GRASS(2, ','), SWAMP(5, '~'), WALL(0, '#');

    private final int cost;
    private final char symbol;

    Terrain(int cost, char symbol) {
        this.cost = cost;
        this.symbol = symbol;
    }

    int getCost() {
        return cost;
    }

    char getSymbol() {
        return symbol;
    }

    boolean isPassable() {
        return this != WALL;
    }
}

record Position(int x, int y) {
    int distanceTo(Position other) {
        return Math.abs(x - other.x) + Math.abs(y - other.y);
    }

    @Override
    public String toString() {
        return "(" + x + ", " + y + ")";
    }
}

record Path(List<Position> positions, int cost) {
    @Override
    public String toString() {
        return positions.get(0) + " to " + positions.get(positions.size() - 1) + " costs " + cost
                + " in " + positions.size() + " steps";
    }
}

class Grid {
    private final int width;
    private final int height;
    private final Terrain[][] cells;

    Grid(int width, int height, Random random) {
        this.width = width;
        this.height = height;
        this.cells = new Terrain[height][width];
        for (int y = 0; y < height; y++) {
            for (int x = 0; x < width; x++) {
                cells[y][x] = randomTerrain(random);
            }
        }
    }

    private static Terrain randomTerrain(Random random) {
        int roll = random.nextInt(100);
        if (roll < 30) {
            return Terrain.WALL;
        } else if (roll < 45) {
            return Terrain.SWAMP;
        } else if (roll < 75) {
            return Terrain.GRASS;
        }
        return Terrain.ROAD;
    }

    boolean isInside(Position position) {
        return position.x() >= 0 && position.x() < width && position.y() >= 0 && position.y() < height;
    }

    Terrain terrainAt(Position position) {
        return cells[position.y()][position.x()];
    }

    Position randomOpenPosition(Random random) {
        while (true) {
            Position position = new Position(random.nextInt(width), random.nextInt(height));
            if (terrainAt(position).isPassable()) {
                return position;
            }
        }
    }

    List<Position> neighbours(Position position) {
        List<Position> result = new ArrayList<>(4);
        int[][] directions = {{0, 1}, {1, 0}, {0, -1}, {-1, 0}};
        for (int[] direction : directions) {
            Position next = new Position(position.x() + direction[0], position.y() + direction[1]);
            if (isInside(next) && terrainAt(next).isPassable()) {
                result.add(next);
            }
        }
        return result;
    }

    int countReachable(Position start) {
        Set<Position> seen = new HashSet<>();
        Deque<Position> queue = new ArrayDeque<>();
        seen.add(start);
        queue.add(start);
        while (!queue.isEmpty()) {
            Position current = queue.poll();
            for (Position next : neighbours(current)) {
                if (seen.add(next)) {
                    queue.add(next);
                }
            }
        }
        return seen.size();
    }
}

/** A place on the way, with the place before it and what it costs to get there. */
class Node implements Comparable<Node> {
    private final Position position;
    private final Node previous;
    private final int cost;
    private final int estimate;

    Node(Position position, Node previous, int cost, int estimate) {
        this.position = position;
        this.previous = previous;
        this.cost = cost;
        this.estimate = estimate;
    }

    Position getPosition() {
        return position;
    }

    Node getPrevious() {
        return previous;
    }

    int getCost() {
        return cost;
    }

    @Override
    public int compareTo(Node other) {
        int byEstimate = Integer.compare(estimate, other.estimate);
        return byEstimate != 0 ? byEstimate : Integer.compare(other.cost, cost);
    }
}

class Search {
    private final Grid grid;
    private int visited;

    Search(Grid grid) {
        this.grid = grid;
    }

    int getVisited() {
        return visited;
    }

    Path find(Position start, Position goal) {
        visited = 0;
        PriorityQueue<Node> open = new PriorityQueue<>();
        Map<Position, Integer> best = new HashMap<>();
        open.add(new Node(start, null, 0, start.distanceTo(goal)));
        best.put(start, 0);
        while (!open.isEmpty()) {
            Node node = open.poll();
            Position position = node.getPosition();
            if (position.equals(goal)) {
                return walkBack(node);
            }
            if (node.getCost() > best.get(position)) {
                continue;
            }
            visited++;
            for (Position next : grid.neighbours(position)) {
                int cost = node.getCost() + grid.terrainAt(next).getCost();
                Integer known = best.get(next);
                if (known == null || cost < known) {
                    best.put(next, cost);
                    open.add(new Node(next, node, cost, cost + next.distanceTo(goal)));
                }
            }
        }
        return null;
    }

    private Path walkBack(Node last) {
        List<Position> positions = new ArrayList<>();
        for (Node node = last; node != null; node = node.getPrevious()) {
            positions.add(node.getPosition());
        }
        Collections.reverse(positions);
        return new Path(positions, last.getCost());
    }
}
