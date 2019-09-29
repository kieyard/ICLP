#imports necassary scripts
import tkinter as tk 
import DragAndDropFrames as DnDF 
import Setup_Palette
import ICLP_Canvas

#make layer/vis/lock button with passed in layer name
class MakeCanvasLayerAndButtons():
	def __init__ (self, master, grandMaster, text, relx, rely, relheight, colour, *args, **kwargs):
		self.master = master
		self.grandMaster = grandMaster
		self.relx = relx
		self.rely = rely
		self.text = text
		self.relheight = relheight
		self.colour = colour
		self.MakeButtons()


	def MakeButtons(self):
		LayerButton = tk.Button(self.master, text = self.text , bg = "grey" , fg = "white", command = lambda: ICLP_Canvas.Set_Current_Layer_Colour(self.colour))
		LayerButton.place(relx = self.relx, rely = self.rely, relwidth = 0.6, relheight = self.relheight)

		isVisableButton = tk.Button(self.master, text = "Vis", bg = "grey", fg = "white")
		isVisableButton.place(relx = self.relx + 0.6, rely = self.rely, relwidth = 0.2, relheight = self.relheight)

		isLockedButton = tk.Button(self.master, text = "Lock", bg = "grey", fg = "white")
		isLockedButton.place(relx = self.relx + 0.8, rely = self.rely, relwidth = 0.2, relheight = self.relheight)

#makes text box and "add layer" button that calls the CreateLayer function
def CreateLayerFrame(master):
	#creates frame fro layers to go into
	global LayerFrame
	global root
	root = master
	LayerFrame = DnDF.DnDFrame(root, bg = Setup_Palette.FRAME_COLOUR, highlightbackground = Setup_Palette.FRAME_BORDER_COLOUR, highlightthickness=5)
	LayerFrame.place(relx = 0, rely = 0.15, relwidth = 0.1, relheight = 0.85)

	global layersmade
	layersmade = 0

	#text box to label new layers
	global LayerNameBox
	LayerNameBox = tk.Entry(LayerFrame)
	LayerNameBox.place(relx = 0, rely = 0.9, relwidth = 1, relheight = 0.05)
	#LayerNameBox.focus_set()

	#calls function to make new layer
	AddLayerButton = tk.Button(LayerFrame, text = "ADD LAYER", command = CreateLayer)
	AddLayerButton.place(relx = 0, rely = 0.95, relwidth = 1, relheight = 0.05)

	CreateLayer(name = "Red", colour = "red")
	CreateLayer(name = "Blue", colour = "#5d8aa8")
	CreateLayer(name = "Green", colour = "green")
	CreateLayer(name = "White", colour = "white")


#calls the MakeCanvasLayerAndButtons with passed in layer name from text box
def CreateLayer(**kwargs):
	name = kwargs.get("name", LayerNameBox.get())
	colour = kwargs.get("colour", "pink")

	global layersmade
	MakeCanvasLayerAndButtons(LayerFrame, root, name, 0, 0.05 * layersmade, 0.05, colour )
	layersmade = layersmade + 1