#imports necassary scripts
import tkinter as tk 
import DragAndDropFrames as DnDF 
import Setup_Palette

#makes frame and buttons when called from other script
class MakeFrameAndButtons():
	def __init__ (self, master, name, relx, rely, relwidth, relheight, rows, columns, buttondict, *args, **kwargs):
		#assigns all class parameters to the instance version of itself
		self.master = master
		self.name = name
		self.relx = relx
		self.rely = rely
		self.relwidth = relwidth
		self.relheight = relheight
		self.columns = columns
		self.rows = rows
		self.buttondict = buttondict
		self.MakeFrame()
		self.MakeButtons()

	def MakeFrame(self):
		#makes the frame with the parameters given to the class call
		self.name = DnDF.DnDFrame(self.master, bg = Setup_Palette.FRAME_COLOUR, highlightbackground = Setup_Palette.FRAME_BORDER_COLOUR, highlightthickness=5)
		self.name.place(relx = self.relx, rely = self.rely, relwidth = self.relwidth, relheight = self.relheight)

	def MakeButtons(self):
		#makes the buttons from the dictionary thats passed into the class 
		for key in self.buttondict:
			button = tk.Button(self.name, text = key, bg = Setup_Palette.BUTTON_COLOUR, fg = Setup_Palette.BUTTON_TEXT_COLOUR, bd = Setup_Palette.BUTTON_BORDER_SIZE, command =  self.buttondict[key][0])
			button.place(relx = self.buttondict[key][1]/self.columns , rely = self.buttondict[key][2]/self.rows, relwidth = 1/self.columns, relheight = 1/self.rows)
			
