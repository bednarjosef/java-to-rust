import java.util.ArrayList;
import java.util.List;

/**
 * Methods that set a few fields, called once each with what the object has already: some of it is
 * still the same when its turn comes, and some is not.
 */
public class SettersInARow {
  static final class Bolt {
    private int x;
    private int y;
    private int startX;
    private int startY;
    private int aimX;
    private int aimY;
    private int aimZ = 3;

    Bolt(int x, int y) {
      this.x = x;
      this.y = y;
    }

    void setStart(int newStartX, int newStartY) {
      startX = newStartX;
      startY = newStartY;
    }

    void setAim(int newAimX, int newAimY, int newAimZ) {
      aimX = newAimX;
      aimY = newAimY;
      aimZ = newAimZ;
    }

    void moveTo(int newX, int newY) {
      x = newX;
      y = newY;
    }

    void turnTo(int newAimX, int newAimY) {
      aimX = newAimX;
      aimY = newAimY;
    }

    int getX() {
      return x;
    }

    int getY() {
      return y;
    }

    int getAimX() {
      return aimX;
    }

    int getAimY() {
      return aimY;
    }

    int getAimZ() {
      return aimZ;
    }

    @Override
    public String toString() {
      return x + "," + y + " from " + startX + "," + startY + " to " + aimX + "," + aimY + "," + aimZ;
    }
  }

  static void hook(Bolt bolt, int far) {
    bolt.setAim(far * 2, far + 5, bolt.getAimZ());
    bolt.setStart(bolt.getX(), bolt.getY());
    bolt.moveTo(bolt.getX() + 1, bolt.getY() - bolt.getX());
  }

  /** The second value is the one from before the first one is set. */
  static void turn(Bolt bolt) {
    bolt.turnTo(bolt.getAimY(), bolt.getAimX());
  }

  public static void main(String[] args) {
    List<Bolt> bolts = new ArrayList<>();
    for (int i = 1; i < 5; i++) {
      bolts.add(new Bolt(i * 3, i * i));
    }
    for (int round = 0; round < 3; round++) {
      for (Bolt bolt : bolts) {
        hook(bolt, round);
        if (bolt.getX() % 2 == 0) {
          turn(bolt);
        }
        System.out.println(bolt);
      }
    }
  }
}
