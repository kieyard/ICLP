#imports necasary scrits
import tkinter as tk

#sets up mouse key bindings to make frames dragable
def make_draggable(widget):
    widget.bind("<Button-1>", on_drag_start)
    widget.bind("<B1-Motion>", on_drag_motion)

#gets frames start location
def on_drag_start(event):
    widget = event.widget
    widget._drag_start_x = event.x
    widget._drag_start_y = event.y

#gets current mouse location and updates frame location
def on_drag_motion(event):
    widget = event.widget
    x = widget.winfo_x() - widget._drag_start_x + event.x
    y = widget.winfo_y() - widget._drag_start_y + event.y
    widget.place(x=x, y=y)

#calls make dragable function for passes in tk.frame
class DragDrop:
    def __init__(self, *args, **kwargs):
        super().__init__(*args, **kwargs)

        make_draggable(self)

#calls DragDrop class for passed in tk.frame
class DnDFrame(DragDrop, tk.Frame):
    pass