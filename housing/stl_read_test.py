import build123d as bd
from cad import model, stl


@model
def stl_read():
    return stl.read("bike_hmi_3.stl")


if __name__ == "__main__":
    stl_read()
